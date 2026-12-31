//! #155 part 10 against Postgres: what enters a month whose guide has a payment, as the release that
//! turns `SECOND_GUIDE_ACTIVE` on writes it.
use super::*;
use crate::application::repositories::traits::unit_of_work::MonthPayable;
use crate::enterprise::entities::monthly_withholding::describe;
use crate::infra::database::unit_of_work::PgUnitOfWork;

const C: i64 = 9_780;
const E: i64 = 16_300;
const RAISED: i64 = 19_560;

impl Case {
    async fn opening(pool: &PgPool) -> Self {
        let mut case = Self::new(pool).await;
        case.open_next_guides();
        case
    }

    fn open_next_guides(&mut self) {
        self.docs.repositories.unit_of_work =
            Arc::new(PgUnitOfWork::new(self.pool().clone()).opening_next_guides());
    }

    async fn title(&self, id: Uuid) -> Title {
        self.docs
            .repositories
            .titles
            .find(self.docs.company_id(), id)
            .await
            .unwrap()
            .unwrap()
    }

    /// As while what leaves a guide shrinks it: one left with nothing is removed.
    async fn take_taxes_off(&self, purchase: &Purchase) {
        let update =
            UpdatePurchaseUseCase::new(self.docs.repositories.clone(), self.docs.kit.ports.clone());
        self.set_taxes_by(update, purchase, vec![]).await.unwrap();
    }

    /// The purchase's tax goes from R$ 163,00 to R$ 195,60. No route does it yet.
    async fn raise(
        &self,
        purchase: &Purchase,
        month: &str,
    ) -> Result<bool, shared_kernel::RepositoryError> {
        self.raise_by(purchase, month, RAISED - E).await
    }

    async fn raise_by(
        &self,
        purchase: &Purchase,
        month: &str,
        delta: i64,
    ) -> Result<bool, shared_kernel::RepositoryError> {
        sqlx::query(
            "UPDATE finance.purchase_withholdings SET amount = amount + $2 WHERE purchase_id = $1",
        )
        .bind(purchase.id())
        .bind(delta)
        .execute(self.pool())
        .await
        .unwrap();
        let month = MonthlyWithholding::new(&self.funrural, date(month));
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "test",
            purchase.id(),
        ));
        changes.monthly_withholdings.push(MonthlyWithholdingChange {
            purchase_id: purchase.id(),
            month,
            delta,
            payable: Some(MonthPayable {
                description: describe("Funrural", month.month()),
                category_id: self.category().await,
            }),
            exit: None,
        });
        self.docs.repositories.unit_of_work.commit(changes).await
    }

    async fn all_guides(&self) -> Vec<Guide> {
        self.guides(self.docs.company_id(), GuideFilter::default())
            .await
    }

    /// 09/2026 with guide 1 paid, of two purchases, and guide 2 of two more, with nothing paid.
    async fn paid_and_open(&self) -> ([Purchase; 4], [Title; 2]) {
        let a = self.purchase("2026-09-05").await;
        let b = self.purchase("2026-09-06").await;
        self.settle_month("2026-09-01", 2 * FUNRURAL).await;
        let c = self.purchase_withholding("2026-09-07", C).await;
        let e = self.purchase_withholding("2026-09-08", E).await;
        let guides = self.all_guides().await;
        assert_eq!(guides.len(), 2);
        let first = self.title(guides[0].title_id).await;
        let second = self.title(guides[1].title_id).await;
        ([a, b, c, e], [first, second])
    }
}

#[sqlx::test(migrations = false)]
async fn a_new_amount_in_a_paid_month_opens_a_second_guide(pool: PgPool) {
    let case = Case::opening(&pool).await;
    case.purchase("2026-09-05").await;
    case.settle_month("2026-09-01", FUNRURAL).await;
    let first = case.month("2026-09-01").await.unwrap();

    let entered = case.purchase_withholding("2026-09-06", E).await;

    let guides = case.all_guides().await;
    let second = case.title(guides[1].title_id).await;
    assert_eq!(
        guides.iter().map(figures).collect::<Vec<_>>(),
        [
            (first.id(), 1, [FUNRURAL, FUNRURAL, 0, 0], "settled"),
            (second.id(), 2, [E, 0, 0, 0], "open")
        ]
    );
    assert_eq!(second.description(), "Funrural retido em 09/2026 (guia 2)");
    assert_eq!(
        (second.origin(), second.partner_id(), second.category_id()),
        (first.origin(), first.partner_id(), first.category_id())
    );
    assert_eq!(second.installments()[0].due_on(), date("2026-10-20"));
    assert_eq!(case.guide_kept(&entered).await, Some(second.id()));
    assert_eq!(case.title(first.id()).await, first);
}

#[sqlx::test(migrations = false)]
async fn a_partly_paid_guide_never_grows(pool: PgPool) {
    let case = Case::opening(&pool).await;
    for (month, days, paid) in [
        ("2026-08-01", ["2026-08-05", "2026-08-06"], 20_000),
        ("2026-09-01", ["2026-09-05", "2026-09-06"], 1),
    ] {
        case.purchase(days[0]).await;
        case.settle_month(month, paid).await;
        let first = case.month(month).await.unwrap();

        let entered = case.purchase_withholding(days[1], C).await;

        assert_eq!(case.title(first.id()).await, first);
        assert_eq!(first.open_amount(), FUNRURAL - paid);
        let second = case.title(case.guide_kept(&entered).await.unwrap()).await;
        assert_ne!(second.id(), first.id());
        assert_eq!(second.amount(), C);
    }
}

#[sqlx::test(migrations = false)]
async fn a_new_amount_goes_to_the_newest_guide_with_nothing_paid(pool: PgPool) {
    let case = Case::opening(&pool).await;
    case.purchase("2026-09-05").await;
    let changed = case.purchase("2026-09-06").await;
    case.set_taxes(&changed, vec![]).await.unwrap();
    case.settle_month("2026-09-01", FUNRURAL).await;
    let first = case.month("2026-09-01").await.unwrap();
    let on_first = (
        first.id(),
        1,
        [2 * FUNRURAL, 2 * FUNRURAL, FUNRURAL, 0],
        "settled",
    );

    case.set_taxes(&changed, vec![case.funrural.id()])
        .await
        .unwrap();
    case.purchase_withholding("2026-09-07", C).await;

    let second = case.all_guides().await[1].title_id;
    assert_eq!(
        case.figures().await,
        [on_first, (second, 2, [FUNRURAL + C, 0, 0, 0], "open")]
    );

    case.docs.settle(&case.title(second).await, 1, 0, 0).await;
    let entered = case.purchase_withholding("2026-09-08", E).await;

    let third = case.guide_kept(&entered).await.unwrap();
    assert_eq!(
        case.figures().await,
        [
            on_first,
            (second, 2, [FUNRURAL + C, 1, 0, 0], "partial"),
            (third, 3, [E, 0, 0, 0], "open")
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn what_the_forced_recompute_puts_in_a_paid_month_opens_a_second_guide(pool: PgPool) {
    let case = Case::opening(&pool).await;
    case.purchase("2026-09-05").await;
    case.settle_month("2026-09-01", FUNRURAL).await;
    let first = case.month("2026-09-01").await.unwrap();
    let moved = case.purchase_withholding("2026-10-05", E).await;
    case.note(&moved, Some("2026-09-20"), 1, false).await;
    assert_eq!(
        case.stored(&moved).await.competence().month(),
        month("2026-10-01")
    );
    let mover = case.mover().opening_next_guides();
    let Recomputed::Planned(dry) = mover.dry_run(&case.plan_request(true)).await.unwrap() else {
        panic!("the dry run is a plan");
    };
    let september = dry
        .plan
        .months
        .iter()
        .find(|figures| figures.month == month("2026-09-01"))
        .unwrap();
    assert_eq!(
        (september.payable_before, september.payable_after),
        (FUNRURAL, FUNRURAL + E)
    );

    let applied = mover
        .apply(&ApplyRequest {
            plan: case.plan_request(true),
            plan_digest: dry.digest,
            run_id: Uuid::now_v7(),
            actor: case.docs.owner(),
            category_id: case.category().await,
            note: Some("Conferido com o contador".to_string()),
        })
        .await
        .unwrap();

    assert!(matches!(applied, Recomputed::Planned(_)));
    let second = case.guide_kept(&moved).await.unwrap();
    assert_eq!(
        case.figures().await,
        [
            (first.id(), 1, [FUNRURAL, FUNRURAL, 0, 0], "settled"),
            (second, 2, [E, 0, 0, 0], "open")
        ]
    );
    assert_eq!(case.title(first.id()).await, first);
}

#[sqlx::test(migrations = false)]
async fn two_purchases_at_the_same_moment_open_one_second_guide(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let only = case.purchase("2026-08-05").await;
    case.leave(&only).await.unwrap();
    case.purchase("2026-09-05").await;
    case.settle_month("2026-09-01", FUNRURAL).await;

    for (month, days) in [
        ("2026-08-01", ["2026-08-06", "2026-08-07"]),
        ("2026-09-01", ["2026-09-06", "2026-09-07"]),
    ] {
        let mut holding = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM finance.monthly_withholdings WHERE month = $1 FOR UPDATE")
            .bind(date(month))
            .execute(&mut *holding)
            .await
            .unwrap();
        let (c, e, ()) = tokio::join!(
            case.purchase_withholding(days[0], C),
            case.purchase_withholding(days[1], E),
            async {
                wait_for_two_locks(&pool).await;
                holding.commit().await.unwrap();
            }
        );

        let second = case.guide_kept(&c).await.unwrap();
        assert_eq!(case.guide_kept(&e).await, Some(second));
        let of_month: Vec<Guide> = case
            .all_guides()
            .await
            .into_iter()
            .filter(|guide| guide.month == date(month))
            .collect();
        assert_eq!(of_month.len(), 2);
        assert_eq!(figures(&of_month[1]), (second, 2, [C + E, 0, 0, 0], "open"));
    }
}

async fn wait_for_two_locks(pool: &PgPool) {
    for _ in 0..500 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting > 1 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the two purchases did not wait");
}

#[sqlx::test(migrations = false)]
async fn undoing_a_purchase_of_the_second_guide_never_changes_the_first(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let ([_, _, c, e], [first, second]) = case.paid_and_open().await;
    let on_first = (first.id(), 1, [2 * FUNRURAL, 2 * FUNRURAL, 0, 0], "settled");

    case.leave(&e).await.unwrap();

    assert_eq!(
        case.figures().await,
        [on_first, (second.id(), 2, [C + E, E, E, 0], "open")]
    );

    case.leave(&c).await.unwrap();

    assert_eq!(
        case.figures().await,
        [
            on_first,
            (second.id(), 2, [C + E, C + E, C + E, 0], "reversed")
        ]
    );
    assert_eq!(case.title(first.id()).await, first);
}

#[sqlx::test(migrations = false)]
async fn undoing_a_purchase_of_the_first_guide_never_changes_the_second(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let ([_, b, _, _], [first, second]) = case.paid_and_open().await;

    case.leave(&b).await.unwrap();

    assert_eq!(case.tax_status(&b).await, WithholdingStatus::Reverted);
    assert_eq!(
        case.figures().await,
        [
            (
                first.id(),
                1,
                [2 * FUNRURAL, 2 * FUNRURAL, 0, FUNRURAL],
                "settled"
            ),
            (second.id(), 2, [C + E, 0, 0, 0], "open")
        ]
    );
    assert_eq!(case.title(first.id()).await, first);
    assert_eq!(case.title(second.id()).await, second);
}

#[sqlx::test(migrations = false)]
async fn a_guide_that_grew_keeps_its_amount_when_the_next_one_opens(pool: PgPool) {
    let mut case = Case::new(&pool).await;
    case.purchase("2026-08-05").await;
    case.settle_month("2026-08-01", FUNRURAL).await;
    case.purchase_withholding("2026-08-06", E).await;
    let grown = case.month("2026-08-01").await.unwrap();
    assert_eq!(grown.open_amount(), E);
    case.open_next_guides();

    let after_grown = case.purchase_withholding("2026-08-07", C).await;

    let next = case.guide_kept(&after_grown).await.unwrap();
    assert_eq!(case.title(next).await.amount(), C);
    assert_eq!(case.title(grown.id()).await, grown);
}

#[sqlx::test(migrations = false)]
async fn a_guide_keeps_its_amounts_when_a_tax_comes_back(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let changed = case.purchase("2026-10-05").await;
    case.purchase("2026-10-06").await;
    case.settle_month("2026-10-01", 20_000).await;
    let october = case.month("2026-10-01").await.unwrap();
    case.set_taxes(&changed, vec![]).await.unwrap();
    assert_eq!(case.tax_status(&changed).await, WithholdingStatus::Reverted);
    case.set_taxes(&changed, vec![case.funrural.id()])
        .await
        .unwrap();
    assert_eq!(case.tax_status(&changed).await, WithholdingStatus::Withheld);
    assert_eq!(case.guide_kept(&changed).await, None);
    assert_eq!(case.month("2026-10-01").await.unwrap(), october);
}

#[sqlx::test(migrations = false)]
async fn a_guide_keeps_its_amounts_when_a_payment_comes_back(pool: PgPool) {
    let case = Case::opening(&pool).await;
    case.purchase("2026-09-05").await;
    let first = case.month("2026-09-01").await.unwrap();
    let payment = case.docs.settle(&first, FUNRURAL, 0, 0).await;
    let on_second = case.purchase_withholding("2026-09-06", E).await;
    let second = case.guide_kept(&on_second).await.unwrap();
    case.docs.reverse(&payment).await;
    let entered = case.purchase_withholding("2026-09-07", C).await;

    assert_eq!(case.guide_kept(&entered).await, Some(second));
    assert_eq!(case.title(second).await.amount(), E + C);
    let first = case.title(first.id()).await;
    assert_eq!((first.amount(), first.settled()), (FUNRURAL, 0));
}

#[sqlx::test(migrations = false)]
async fn a_due_day_change_moves_only_the_guides_with_nothing_paid(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let only = case.purchase("2026-07-06").await;
    case.leave(&only).await.unwrap();
    case.purchase("2026-08-05").await;
    case.settle_month("2026-08-01", FUNRURAL).await;
    let mut second_of = Vec::new();
    for (month, days) in [
        ("2026-09-01", ["2026-09-05", "2026-09-06"]),
        ("2026-10-01", ["2026-10-05", "2026-10-06"]),
    ] {
        case.purchase(days[0]).await;
        case.settle_month(month, FUNRURAL).await;
        let entered = case.purchase(days[1]).await;
        second_of.push(case.guide_kept(&entered).await.unwrap());
    }
    case.close("2026-10-01").await;

    assert_eq!(case.change_due_day().await, (1, 2));

    let guides = case.all_guides().await;
    assert_eq!(guides.len(), 6);
    for guide in guides {
        let due_on = case.title(guide.title_id).await.installments()[0].due_on();
        let day = if guide.title_id == second_of[0] {
            "15"
        } else {
            "20"
        };
        assert_eq!(due_on.format("%d").to_string(), day, "{}", guide.month);
    }
}

#[sqlx::test(migrations = false)]
async fn a_tax_that_grows_puts_only_the_difference_on_another_guide(pool: PgPool) {
    let case = Case::opening(&pool).await;
    for (month, days, paid, next_open) in [
        ("2026-07-01", ["2026-07-06", "2026-07-07"], E, true),
        ("2026-08-01", ["2026-08-05", "2026-08-06"], E, false),
        ("2026-09-01", ["2026-09-05", "2026-09-06"], 1, false),
    ] {
        let raised = case.purchase_withholding(days[0], E).await;
        case.settle_month(month, paid).await;
        let first = case.month(month).await.unwrap();
        let entered = if next_open {
            case.purchase_withholding(days[1], C).await;
            C
        } else {
            0
        };

        assert!(case.raise(&raised, month).await.unwrap());

        assert_eq!(case.title(first.id()).await, first);
        assert_eq!(case.guide_kept(&raised).await, None);
        let stored = case.stored(&raised).await;
        let pieces = stored.withholdings()[0].by_guide();
        assert_eq!(pieces[0], (None, E));
        assert_eq!((pieces.len(), pieces[1].1), (2, RAISED - E));
        let second = case.title(pieces[1].0.unwrap()).await;
        assert_eq!(second.amount(), entered + RAISED - E);
        assert_eq!(second.origin(), first.origin());
    }
}

#[sqlx::test(migrations = false)]
async fn a_tax_put_back_is_billed_when_its_own_guide_was_removed(pool: PgPool) {
    let case = Case::opening(&pool).await;
    case.purchase("2026-09-05").await;
    case.settle_month("2026-09-01", FUNRURAL).await;
    let raised = case.purchase_withholding("2026-09-06", E).await;
    let second = case.guide_kept(&raised).await.unwrap();
    let payment = case.docs.settle(&case.title(second).await, E, 0, 0).await;
    let entered = case.purchase_withholding("2026-09-07", C).await;
    let third = case.guide_kept(&entered).await.unwrap();
    assert!(case.raise(&raised, "2026-09-01").await.unwrap());
    case.docs.reverse(&payment).await;
    case.docs.settle(&case.title(third).await, 1, 0, 0).await;
    case.take_taxes_off(&raised).await;
    assert!(
        case.all_guides()
            .await
            .iter()
            .all(|guide| guide.title_id != second)
    );

    case.set_taxes(&raised, vec![case.funrural.id()])
        .await
        .unwrap();

    let pieces = case.stored(&raised).await.withholdings()[0].by_guide();
    let fourth = pieces[1].0.unwrap();
    assert_eq!(
        pieces,
        [(Some(third), RAISED - E), (Some(fourth), 2 * E - RAISED)]
    );
    assert_eq!(case.title(fourth).await.amount(), 2 * E - RAISED);
    let billed: i64 = case
        .all_guides()
        .await
        .iter()
        .map(|guide| guide.amount)
        .sum();
    assert_eq!(billed, FUNRURAL + E + C);
}

#[sqlx::test(migrations = false)]
async fn a_tax_that_grows_on_an_unpaid_guide_stays_on_it_with_a_newer_one_open(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let raised = case.purchase_withholding("2026-09-05", E).await;
    let first = case.month("2026-09-01").await.unwrap();
    let payment = case.docs.settle(&first, E, 0, 0).await;
    let entered = case.purchase_withholding("2026-09-06", C).await;
    let second = case.guide_kept(&entered).await.unwrap();
    case.docs.reverse(&payment).await;

    assert!(case.raise(&raised, "2026-09-01").await.unwrap());

    assert_eq!(
        case.figures().await,
        [
            (first.id(), 1, [RAISED, 0, 0, 0], "open"),
            (second, 2, [C, 0, 0, 0], "open")
        ]
    );
    assert_eq!(case.guide_kept(&raised).await, None);
}

#[path = "guide_parts_tests.rs"]
mod parts;
