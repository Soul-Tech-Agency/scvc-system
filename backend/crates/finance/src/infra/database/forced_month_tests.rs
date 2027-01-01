//! #172 against Postgres: the owner's forced correction of a month, guide by guide, as the release
//! that turns `GUIDE_REVERSAL_ACTIVE` and `SECOND_GUIDE_ACTIVE` on answers it.
use super::*;
use crate::application::repositories::traits::competence_mover::Planned;
use crate::enterprise::value_objects::competence_plan::{GuideAmounts, Plan};

const ANA: i64 = 32_600;
const PAID: i64 = 20_000;

type Line = (Option<Uuid>, [i64; 4], [i64; 4]);

fn lines(plan: &Plan) -> Vec<Line> {
    let amounts = |of: GuideAmounts| [of.original, of.reversed, of.paid, of.open()];
    plan.guides
        .iter()
        .map(|guide| (guide.guide_id, amounts(guide.before), amounts(guide.after)))
        .collect()
}

impl Case {
    fn by_guide(&self) -> PgCompetence {
        self.mover().reversing_guides().opening_next_guides()
    }

    async fn forced_plan(&self, mover: &PgCompetence) -> Planned {
        let Recomputed::Planned(planned) = mover.dry_run(&self.plan_request(true)).await.unwrap()
        else {
            panic!("the dry run is a plan");
        };
        planned
    }

    async fn forced_apply(&self, mover: &PgCompetence, digest: &str) -> Recomputed {
        mover
            .apply(&ApplyRequest {
                plan: self.plan_request(true),
                plan_digest: digest.to_string(),
                run_id: Uuid::now_v7(),
                actor: self.docs.owner(),
                category_id: self.category().await,
                note: Some("Conferido com o contador".to_string()),
            })
            .await
            .unwrap()
    }

    async fn reversals(&self) -> Vec<(Option<Uuid>, i64, String)> {
        sqlx::query_as("SELECT purchase_id, amount, reason FROM finance.offsets")
            .fetch_all(self.pool())
            .await
            .unwrap()
    }

    /// The same company withholds Senar too, 0.20%.
    async fn add_senar(&self) {
        let senar = WithholdingTax::new(WithholdingTaxDraft {
            company_id: self.docs.company_id(),
            name: "Senar",
            rate: WithholdingRate::new(20).unwrap(),
            withheld_by_default: true,
            active: true,
            payee_id: self.docs.kit.government,
            due_day: 20,
            due_day_adjustment:
                crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment::None,
        })
        .unwrap();
        self.save_guide(|changes| changes.withholding_taxes.push(Stored::New(senar)))
            .await;
    }

    /// 09/2026 owes R$ 489,00, with R$ 200,00 paid, and 10/2026 R$ 326,00. The note of the purchase
    /// of R$ 163,00 is of 10/2026.
    async fn paid_in_part(&self) -> (Purchase, [Uuid; 2]) {
        let moved = self.purchase_withholding("2026-09-05", E).await;
        self.purchase_withholding("2026-09-06", ANA).await;
        self.settle_month("2026-09-01", PAID).await;
        self.purchase_withholding("2026-10-05", ANA).await;
        self.note(&moved, Some("2026-10-02"), 1, false).await;
        let september = self.month("2026-09-01").await.unwrap().id();
        let october = self.month("2026-10-01").await.unwrap().id();
        (moved, [september, october])
    }
}

#[sqlx::test(migrations = false)]
async fn the_forced_dry_run_answers_each_guide_and_saves_nothing(pool: PgPool) {
    let case = Case::new(&pool).await;
    let (moved, [september, october]) = case.paid_in_part().await;
    let (stored, before) = (case.stored(&moved).await, case.figures().await);

    let planned = case.forced_plan(&case.by_guide()).await;

    assert_eq!(
        lines(&planned.plan),
        [
            (
                Some(september),
                [E + ANA, 0, PAID, 28_900],
                [E + ANA, E, PAID, 12_600]
            ),
            (Some(october), [ANA, 0, 0, ANA], [ANA + E, 0, 0, ANA + E])
        ]
    );
    assert_eq!(case.figures().await, before);
    assert_eq!(case.stored(&moved).await.version(), stored.version());

    case.settle_month("2026-09-01", 1).await;
    assert!(matches!(
        case.forced_apply(&case.by_guide(), &planned.digest).await,
        Recomputed::PlanChanged
    ));
}

#[sqlx::test(migrations = false)]
async fn the_forced_dry_run_shows_the_guide_a_paid_month_opens(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-05").await;
    case.settle_month("2026-09-01", FUNRURAL).await;
    let moved = case.purchase_withholding("2026-10-05", C).await;
    case.purchase_withholding("2026-10-06", ANA).await;
    case.note(&moved, Some("2026-09-20"), 1, false).await;
    let paid = [FUNRURAL, 0, FUNRURAL, 0];

    let planned = case.forced_plan(&case.by_guide()).await;

    assert_eq!(
        lines(&planned.plan),
        [
            (
                case.month("2026-09-01").await.map(|guide| guide.id()),
                paid,
                paid
            ),
            (None, [0; 4], [C, 0, 0, C]),
            (
                case.month("2026-10-01").await.map(|guide| guide.id()),
                [C + ANA, 0, 0, C + ANA],
                [C + ANA, C, 0, ANA]
            )
        ]
    );
    assert_eq!(planned.plan.guides[1].number, 2);
}

#[sqlx::test(migrations = false)]
async fn with_the_switches_off_the_forced_apply_still_shrinks_the_guide_in_place(pool: PgPool) {
    let case = Case::new(&pool).await;
    let (_, [september, october]) = case.paid_in_part().await;

    let planned = case.forced_plan(&case.mover()).await;
    let applied = case.forced_apply(&case.mover(), &planned.digest).await;

    assert!(planned.plan.guides.is_empty());
    assert!(matches!(applied, Recomputed::Planned(_)));
    assert_eq!(
        case.figures().await,
        [
            (september, 1, [ANA, PAID, 0, 0], "partial"),
            (october, 1, [ANA + E, 0, 0, 0], "open")
        ]
    );
    assert_eq!(case.audits("finance.title.reverse").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_forced_move_out_of_a_partly_paid_guide_is_a_reversal_and_keeps_the_payment(
    pool: PgPool,
) {
    let case = Case::new(&pool).await;
    let (moved, [september, october]) = case.paid_in_part().await;
    let planned = case.forced_plan(&case.by_guide()).await;
    let mover = case.by_guide();

    let (one, two) = tokio::join!(
        case.forced_apply(&mover, &planned.digest),
        case.forced_apply(&mover, &planned.digest)
    );

    let applied = [one, two]
        .iter()
        .filter(|answer| matches!(answer, Recomputed::Planned(_)))
        .count();
    assert_eq!(applied, 1);
    assert_eq!(
        case.figures().await,
        [
            (september, 1, [E + ANA, PAID + E, E, 0], "partial"),
            (october, 1, [ANA + E, 0, 0, 0], "open")
        ]
    );
    assert_eq!(case.title(september).await.open_amount(), 12_600);
    assert_eq!(case.guide_kept(&moved).await, None);
    let stored = case.stored(&moved).await;
    assert_eq!(stored.competence().month(), month("2026-10-01"));
    assert_eq!(stored.competence().pending(), None);
    assert_eq!(
        case.reversals().await,
        [(
            Some(moved.id()),
            E,
            "Retenção saiu do mês: compra mudou de competência".to_string()
        )]
    );
    assert_eq!(case.audits("finance.title.reverse").await, 1);
    assert_eq!(
        case.audits("finance.purchase_withholding.recompute_competence")
            .await,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn what_does_not_fit_in_a_guide_stays_in_it_after_the_forced_apply(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase_withholding("2026-09-05", E).await;
    let ana = case.purchase_withholding("2026-09-06", ANA).await;
    case.settle_month("2026-09-01", PAID).await;
    case.note(&ana, Some("2026-10-02"), 1, false).await;
    let before = case.figures().await;

    for paid_later in [28_900, 0] {
        let planned = case.forced_plan(&case.by_guide()).await;
        let applied = case.forced_apply(&case.by_guide(), &planned.digest).await;

        assert!(matches!(applied, Recomputed::Planned(_)));
        assert_eq!(case.pending_reason(&ana).await, "held_leaving_settled");
        assert!(case.reversals().await.is_empty());
        if paid_later > 0 {
            assert_eq!(case.figures().await, before);
            case.settle_month("2026-09-01", paid_later).await;
        }
    }

    let guide = case.month("2026-09-01").await.unwrap();
    assert_eq!(
        case.figures().await,
        [(guide.id(), 1, [E + ANA, E + ANA, 0, 0], "settled")]
    );
}

#[sqlx::test(migrations = false)]
async fn a_forced_move_into_a_paid_month_opens_its_second_guide_and_reverses_the_other(
    pool: PgPool,
) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-05").await;
    case.settle_month("2026-09-01", FUNRURAL).await;
    let first = case.month("2026-09-01").await.unwrap();
    let moved = case.purchase_withholding("2026-10-05", C).await;
    case.purchase_withholding("2026-10-06", ANA).await;
    let october = case.month("2026-10-01").await.unwrap().id();
    case.note(&moved, Some("2026-09-20"), 1, false).await;

    let planned = case.forced_plan(&case.by_guide()).await;
    let applied = case.forced_apply(&case.by_guide(), &planned.digest).await;

    assert!(matches!(applied, Recomputed::Planned(_)));
    let second = case.guide_kept(&moved).await.unwrap();
    assert_eq!(
        case.figures().await,
        [
            (first.id(), 1, [FUNRURAL, FUNRURAL, 0, 0], "settled"),
            (second, 2, [C, 0, 0, 0], "open"),
            (october, 1, [C + ANA, C, C, 0], "open")
        ]
    );
    assert_eq!(case.title(first.id()).await, first);
    let second = case.title(second).await;
    assert_eq!(second.description(), "Funrural retido em 09/2026 (guia 2)");
    assert_eq!(second.installments()[0].due_on(), date("2026-10-20"));
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_holds_the_forced_move_and_reverses_nothing(pool: PgPool) {
    let case = Case::new(&pool).await;
    let (moved, _) = case.paid_in_part().await;
    case.close("2026-10-01").await;
    let before = case.figures().await;

    let planned = case.forced_plan(&case.by_guide()).await;
    let applied = case.forced_apply(&case.by_guide(), &planned.digest).await;

    assert!(matches!(applied, Recomputed::Planned(_)));
    assert_eq!(case.figures().await, before);
    assert_eq!(case.pending_reason(&moved).await, "held_period_closed");
    assert!(case.reversals().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_payment_and_a_forced_move_at_the_same_moment_never_both_win(pool: PgPool) {
    let case = Case::new(&pool).await;
    let (_, [september, _]) = case.paid_in_part().await;
    let planned = case.forced_plan(&case.by_guide()).await;
    let guide = case.title(september).await;
    let owner = case.docs.owner();
    let register =
        RegisterSettlementUseCase::new(case.docs.repositories.clone(), case.docs.kit.ports.clone());
    let payment = register.handle(
        &owner,
        RegisterSettlementRequest {
            card_id: None,
            installments: None,
            retry: None,
            title_id: september,
            version: Some(guide.version()),
            installment_number: 1,
            account_id: case.docs.account.id(),
            amount: guide.open_amount(),
            interest: 0,
            discount: 0,
            settled_on: date("2026-10-12"),
        },
    );
    let mover = case.by_guide();

    let (paid, applied) = tokio::join!(payment, case.forced_apply(&mover, &planned.digest));

    let moved = matches!(applied, Recomputed::Planned(_));
    assert_ne!(paid.is_ok(), moved);
    let expected = if moved {
        [E + ANA, PAID + E, E, 0]
    } else {
        [E + ANA, E + ANA, 0, 0]
    };
    assert_eq!(case.figures().await[0].2, expected);
}

#[sqlx::test(migrations = false)]
async fn two_forced_moves_out_of_the_same_guide_are_two_reversals(pool: PgPool) {
    const ONE: i64 = 16_301;
    const TWO: i64 = 9_781;
    const PAID_ODD: i64 = 20_001;
    let case = Case::new(&pool).await;
    let one = case.purchase_withholding("2026-09-05", ONE).await;
    let two = case.purchase_withholding("2026-09-06", TWO).await;
    case.purchase_withholding("2026-09-07", ANA).await;
    case.settle_month("2026-09-01", PAID_ODD).await;
    let september = case.month("2026-09-01").await.unwrap().id();
    for purchase in [&one, &two] {
        case.note(purchase, Some("2026-10-02"), 1, false).await;
    }

    let planned = case.forced_plan(&case.by_guide()).await;
    let applied = case.forced_apply(&case.by_guide(), &planned.digest).await;

    assert!(matches!(applied, Recomputed::Planned(_)));
    let october = case.month("2026-10-01").await.unwrap().id();
    let left = ONE + TWO;
    assert_eq!(
        case.figures().await,
        [
            (
                september,
                1,
                [left + ANA, PAID_ODD + left, left, 0],
                "partial"
            ),
            (october, 1, [left, 0, 0, 0], "open")
        ]
    );
    assert_eq!(case.title(september).await.open_amount(), ANA - PAID_ODD);
    let mut reversed: Vec<(Option<Uuid>, i64)> = case
        .reversals()
        .await
        .into_iter()
        .map(|(purchase_id, amount, _)| (purchase_id, amount))
        .collect();
    reversed.sort_by_key(|(_, amount)| -amount);
    assert_eq!(reversed, [(Some(one.id()), ONE), (Some(two.id()), TWO)]);
    assert_eq!(case.audits("finance.title.reverse").await, 2);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_with_two_taxes_leaves_both_guides_or_none(pool: PgPool) {
    const SENAR: i64 = 6_000;
    let case = Case::new(&pool).await;
    case.add_senar().await;
    let moved = case.purchase("2026-09-05").await;
    case.purchase("2026-09-06").await;
    let guides = case.all_guides().await;
    assert_eq!(
        guides
            .iter()
            .map(|guide| (guide.tax_name.as_str(), guide.amount))
            .collect::<Vec<_>>(),
        [("Funrural", 2 * FUNRURAL), ("Senar", 2 * SENAR)]
    );
    let funrural = case.title(guides[0].title_id).await;
    let senar = case.title(guides[1].title_id).await;
    case.docs.settle(&funrural, PAID, 0, 0).await;
    let whole = case.docs.settle(&senar, 2 * SENAR, 0, 0).await;
    case.note(&moved, Some("2026-10-02"), 1, false).await;
    let before = case.figures().await;

    let planned = case.forced_plan(&case.by_guide()).await;
    case.forced_apply(&case.by_guide(), &planned.digest).await;

    assert_eq!(case.figures().await, before);
    assert!(case.reversals().await.is_empty());
    let mut held: Vec<i64> = planned.plan.guides.iter().map(|guide| guide.held).collect();
    held.sort();
    assert_eq!(held, [SENAR, FUNRURAL]);

    case.docs.reverse(&whole).await;
    case.docs
        .settle(&case.title(senar.id()).await, 1_000, 0, 0)
        .await;
    let planned = case.forced_plan(&case.by_guide()).await;
    case.forced_apply(&case.by_guide(), &planned.digest).await;

    assert_eq!(
        case.figures()
            .await
            .into_iter()
            .map(|(_, _, figures, status)| (figures, status))
            .collect::<Vec<_>>(),
        [
            ([2 * FUNRURAL, PAID + FUNRURAL, FUNRURAL, 0], "partial"),
            ([2 * SENAR, 1_000 + SENAR, SENAR, 0], "partial"),
            ([FUNRURAL, 0, 0, 0], "open"),
            ([SENAR, 0, 0, 0], "open")
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_forced_move_is_refused_while_the_month_of_today_is_closed(pool: PgPool) {
    let case = Case::new(&pool).await;
    let (moved, _) = case.paid_in_part().await;
    let current = crate::enterprise::value_objects::calendar::first_of_month(today());
    let before = case.figures().await;
    let planned = case.forced_plan(&case.by_guide()).await;
    case.close(&current.to_string()).await;

    let refused = case
        .by_guide()
        .apply(&ApplyRequest {
            plan: case.plan_request(true),
            plan_digest: planned.digest,
            run_id: Uuid::now_v7(),
            actor: case.docs.owner(),
            category_id: case.category().await,
            note: Some("Conferido com o contador".to_string()),
        })
        .await;

    assert!(matches!(
        refused,
        Err(shared_kernel::RepositoryError::PeriodClosed { .. })
    ));
    assert_eq!(case.figures().await, before);
    assert_eq!(
        case.stored(&moved).await.competence().month(),
        month("2026-09-01")
    );
    assert!(case.reversals().await.is_empty());
}
