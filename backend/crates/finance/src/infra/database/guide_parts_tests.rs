//! #155, FIN-P7, against Postgres: a purchase with its amount on two guides of a month. No version
//! writes it yet, so it is made here by hand.
use super::*;

const PART: i64 = RAISED - E;
const BEFORE_PARTS: &str = "20270316110000";
const PARTS_DOWN: &str =
    include_str!("../../../migrations/20270317100000_add_purchase_withholding_parts.down.sql");

struct Split {
    raised: Purchase,
    entered: Purchase,
    guides: [Uuid; 2],
    payment: Settlement,
}

impl Case {
    /// 09/2026 with guide 1 paid and guide 2 open, `entered` on it. The tax of `raised` went from
    /// R$ 163,00, on guide 1, to R$ 195,60, with the difference on guide 2.
    async fn split(&self) -> Split {
        let raised = self.purchase_withholding("2026-09-05", E).await;
        let first = self.month("2026-09-01").await.unwrap();
        let payment = self.docs.settle(&first, E, 0, 0).await;
        let entered = self.purchase_withholding("2026-09-06", C).await;
        let second = self.guide_kept(&entered).await.unwrap();
        for sql in [
            "UPDATE finance.purchase_withholdings SET amount = amount + $3
             WHERE purchase_id = $1 AND $2::uuid IS NOT NULL",
            "INSERT INTO finance.purchase_withholding_parts
               (purchase_id, tax_id, guide_title_id, amount)
             SELECT purchase_id, tax_id, $2, $3 FROM finance.purchase_withholdings
             WHERE purchase_id = $1",
            "UPDATE finance.installments SET amount = amount + $3
             WHERE title_id = $2 AND $1::uuid IS NOT NULL",
        ] {
            sqlx::query(sql)
                .bind(raised.id())
                .bind(second)
                .bind(PART)
                .execute(self.pool())
                .await
                .unwrap();
        }
        Split {
            raised,
            entered,
            guides: [first.id(), second],
            payment,
        }
    }

    async fn on_each_guide(&self, purchase: &Purchase) -> Vec<(Uuid, i64)> {
        self.withheld_rows(period("2026-09-01", "2026-09-30"))
            .await
            .1
            .into_iter()
            .filter(|row| row.purchase_id == purchase.id())
            .map(|row| (row.guide.unwrap().title_id, row.amount))
            .collect()
    }

    async fn pending_reason(&self, purchase: &Purchase) -> &'static str {
        let stored = self.stored(purchase).await;
        assert_eq!(stored.competence().month(), month("2026-09-01"));
        stored.competence().pending().unwrap().reason().as_str()
    }

    async fn recompute_forced(&self) {
        let Recomputed::Planned(planned) = self
            .mover()
            .dry_run(&self.plan_request(true))
            .await
            .unwrap()
        else {
            panic!("expected a plan");
        };
        self.apply(true, &planned.digest).await;
    }

    async fn mark(&self, purchase: &Purchase, status: &str, amount: i64) {
        sqlx::query(
            "UPDATE finance.purchase_withholdings SET status = $2, amount = $3
             WHERE purchase_id = $1",
        )
        .bind(purchase.id())
        .bind(status)
        .bind(amount)
        .execute(self.pool())
        .await
        .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn an_amount_on_two_guides_reads_on_each_with_what_it_has_there(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let Split {
        raised,
        entered,
        guides: [first, second],
        ..
    } = case.split().await;
    let company_id = case.docs.company_id();
    let september = period("2026-09-01", "2026-09-30");

    assert_eq!(
        case.figures().await,
        [
            (first, 1, [E, E, 0, 0], "settled"),
            (second, 2, [C + PART, 0, 0, 0], "open")
        ]
    );
    let (total, rows) = case.withheld_rows(september).await;
    assert_eq!((total, rows.len()), (3, 3));
    assert_eq!(rows.iter().map(|row| row.amount).sum::<i64>(), RAISED + C);
    assert_eq!(
        case.on_each_guide(&raised).await,
        [(first, E), (second, PART)]
    );

    let repository = &case.docs.repositories.purchase_withholdings;
    let mut waiting: Vec<_> = repository
        .guides_waiting_for_note(company_id, None)
        .await
        .unwrap()
        .into_iter()
        .map(|guide| (guide.title_id, guide.amount, guide.purchase_ids.len()))
        .collect();
    waiting.sort_by_key(|(id, ..)| *id != first);
    assert_eq!(waiting, [(first, E, 1), (second, C + PART, 2)]);
    let of_second = repository
        .purchases_waiting_for_note(company_id, second, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    let mut listed: Vec<_> = of_second
        .items
        .iter()
        .map(|row| (row.amount, row.purchase_id))
        .collect();
    listed.sort();
    assert_eq!(of_second.total, 2);
    assert_eq!(listed, [(PART, raised.id()), (C, entered.id())]);
    let foreign = case.guides(Uuid::now_v7(), GuideFilter::default()).await;
    assert!(foreign.is_empty());

    case.mark(&raised, "reverted", RAISED).await;
    let differences: Vec<i64> = case.figures().await.iter().map(|row| row.2[3]).collect();
    assert_eq!(differences, [E, PART]);

    case.mark(&raised, "reverted", PART).await;
    assert_eq!(case.on_each_guide(&raised).await, [(second, PART)]);
}

#[sqlx::test(migrations = false)]
async fn a_new_purchase_grows_the_open_guide_only_by_what_enters(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let [first, second] = case.split().await.guides;

    case.purchase_withholding("2026-09-07", C).await;

    assert_eq!(
        case.figures().await,
        [
            (first, 1, [E, E, 0, 0], "settled"),
            (second, 2, [2 * C + PART, 0, 0, 0], "open")
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_split_amount_never_changes_month_while_one_of_its_guides_is_paid(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let split = case.split().await;

    case.note(&split.raised, Some("2026-10-02"), 1, false).await;

    let before = case.figures().await;
    assert_eq!(before.len(), 2);
    assert_eq!(
        case.pending_reason(&split.raised).await,
        "held_leaving_settled"
    );
    case.recompute_forced().await;
    assert_eq!(case.figures().await, before);

    case.docs.reverse(&split.payment).await;
    let second = case.title(split.guides[1]).await;
    case.docs.settle(&second, C + PART, 0, 0).await;
    let before = case.figures().await;
    case.recompute_forced().await;

    assert_eq!(case.figures().await, before);
    assert_eq!(
        case.pending_reason(&split.raised).await,
        "held_leaving_settled"
    );
}

#[sqlx::test(migrations = false)]
async fn a_split_amount_keeps_its_guides_when_the_purchase_is_changed_or_undone(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let split = case.split().await;
    let before = case.figures().await;
    let on_each = [(split.guides[0], E), (split.guides[1], PART)];

    let refused = case.set_taxes(&split.raised, vec![]).await;

    assert!(matches!(
        refused,
        Err(shared_kernel::UseCaseError::Domain(
            shared_kernel::DomainError::Rule {
                code: "withholding_month_settled",
                ..
            }
        ))
    ));
    assert_eq!(case.on_each_guide(&split.raised).await, on_each);

    case.leave(&split.raised).await.unwrap();
    case.recompute_forced().await;

    assert_eq!(case.figures().await, before);
    assert_eq!(case.on_each_guide(&split.raised).await, on_each);
    assert_eq!(
        case.tax_status(&split.raised).await,
        WithholdingStatus::Withheld
    );
    assert_eq!(
        case.pending_reason(&split.raised).await,
        "held_leaving_settled"
    );
}

#[sqlx::test(migrations = false)]
async fn the_parts_migration_changes_no_row_and_its_down_loses_none(pool: PgPool) {
    let case = Case::opening(&pool).await;
    case.purchase("2026-08-05").await;
    case.settle_month("2026-08-01", 1_000).await;
    let (rows, figures) = (rows_kept(&pool).await, case.figures().await);

    revert_after(&pool, BEFORE_PARTS).await;
    assert_eq!(rows_kept(&pool).await, rows);
    reapply_after(&pool, BEFORE_PARTS).await;

    assert_eq!(rows_kept(&pool).await, rows);
    assert_eq!(case.figures().await, figures);

    case.split().await;
    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(PARTS_DOWN))
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("would lose them"), "{refused}");

    PurgeCompanyFinanceUseCase::new(
        Arc::new(PgCompanyDataRepository::new(pool.clone())),
        case.docs.repositories.unit_of_work.clone(),
        case.docs.kit.storage.clone(),
    )
    .handle(
        &Actor::system(None, case.docs.company_id()),
        PurgeCompanyFinanceRequest {
            inbox: inbox("finance.CompanyPurged"),
        },
    )
    .await
    .unwrap();
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.purchase_withholding_parts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}
