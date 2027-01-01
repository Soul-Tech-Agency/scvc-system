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
