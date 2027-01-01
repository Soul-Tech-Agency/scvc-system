//! #155, FIN-P7, against Postgres: a purchase with its amount on two guides of a month.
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
        assert!(self.raise(&raised, "2026-09-01").await.unwrap());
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
        self.recompute(true).await;
    }

    async fn recompute(&self, force: bool) {
        let Recomputed::Planned(planned) = self
            .mover()
            .dry_run(&self.plan_request(force))
            .await
            .unwrap()
        else {
            panic!("expected a plan");
        };
        self.apply(force, &planned.digest).await;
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
async fn a_split_purchase_undone_leaves_the_unpaid_guide_and_never_the_paid_one(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let split = case.split().await;
    let [first, second] = split.guides;
    let paid = case.title(first).await;

    assert!(matches!(
        case.set_taxes(&split.raised, vec![]).await,
        Err(shared_kernel::UseCaseError::Domain(
            shared_kernel::DomainError::Rule {
                code: "withholding_month_settled",
                ..
            }
        ))
    ));
    assert_eq!(
        case.on_each_guide(&split.raised).await,
        [(first, E), (second, PART)]
    );

    case.leave(&split.raised).await.unwrap();

    assert_eq!(case.title(first).await, paid);
    assert_eq!(
        case.figures().await,
        [
            (first, 1, [E, E, 0, E], "settled"),
            (second, 2, [C + PART, PART, PART, 0], "open")
        ]
    );
    assert_eq!(case.on_each_guide(&split.raised).await, [(first, E)]);
    assert_eq!(
        case.tax_status(&split.raised).await,
        WithholdingStatus::Reverted
    );
    assert_eq!(parts_kept(&pool).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_tax_taken_off_and_put_back_opens_a_guide_with_what_had_left(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let split = case.split().await;
    let [first, second] = split.guides;
    case.docs.reverse(&split.payment).await;
    let guide = case.title(second).await;
    case.docs.settle(&guide, 1, 0, 0).await;
    let paid = case.title(second).await;

    case.set_taxes(&split.raised, vec![]).await.unwrap();

    assert!(case.title(first).await.is_reversed());
    assert_eq!(case.on_each_guide(&split.raised).await, [(second, PART)]);
    assert_eq!(
        case.tax_status(&split.raised).await,
        WithholdingStatus::Reverted
    );

    let (put_back, entered) = tokio::join!(
        case.set_taxes(&split.raised, vec![case.funrural.id()]),
        case.purchase_withholding("2026-09-08", C)
    );
    put_back.unwrap();

    assert_eq!(case.title(second).await, paid);
    let pieces = case.stored(&split.raised).await.withholdings()[0].by_guide();
    let third = pieces[1].0.unwrap();
    assert_eq!(pieces, [(Some(second), PART), (Some(third), E - PART)]);
    assert_eq!(case.guide_kept(&entered).await, Some(third));
    assert_eq!(case.title(third).await.amount(), C + E - PART);
    assert_eq!(
        case.tax_status(&split.raised).await,
        WithholdingStatus::Withheld
    );
}

#[sqlx::test(migrations = false)]
async fn a_tax_that_grows_twice_adds_to_the_part_or_opens_the_next_guide(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let split = case.split().await;
    let [first, second] = split.guides;

    assert!(
        case.raise_by(&split.raised, "2026-09-01", 100)
            .await
            .unwrap()
    );

    assert_eq!(
        case.on_each_guide(&split.raised).await,
        [(first, E), (second, PART + 100)]
    );
    let guide = case.title(second).await;
    assert_eq!(guide.amount(), C + PART + 100);

    case.docs.settle(&guide, 1, 0, 0).await;
    let paid = case.title(second).await;
    assert!(
        case.raise_by(&split.raised, "2026-09-01", 50)
            .await
            .unwrap()
    );

    assert_eq!(case.title(second).await, paid);
    let figures = case.figures().await;
    assert_eq!(figures.len(), 3);
    assert_eq!((figures[2].1, figures[2].2), (3, [50, 0, 0, 0]));
    let (_, rows) = case.withheld_rows(period("2026-09-01", "2026-09-30")).await;
    assert_eq!(
        rows.iter().map(|row| row.amount).sum::<i64>(),
        figures.iter().map(|row| row.2[0]).sum::<i64>()
    );
}

#[sqlx::test(migrations = false)]
async fn parts_above_the_amount_are_never_saved(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let split = case.split().await;
    let before = case.figures().await;
    let mut purchase = case.stored(&split.raised).await;
    purchase.put_part_on_guide(split.guides[0], RAISED);
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "test",
        purchase.id(),
    ));
    changes.purchases.push(Stored::Changed(purchase));

    let refused = case.docs.repositories.unit_of_work.commit(changes).await;

    assert!(matches!(
        refused,
        Err(shared_kernel::RepositoryError::Conflict(_))
    ));
    assert_eq!(case.figures().await, before);
}

#[sqlx::test(migrations = false)]
async fn a_split_purchase_undone_in_a_closed_month_waits_on_both_guides(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let split = case.split().await;
    let before = case.figures().await;
    case.close("2026-09-01").await;

    case.leave(&split.raised).await.unwrap();

    assert_eq!(case.figures().await, before);
    assert_eq!(
        case.on_each_guide(&split.raised).await,
        [(split.guides[0], E), (split.guides[1], PART)]
    );
    assert_eq!(
        case.tax_status(&split.raised).await,
        WithholdingStatus::Withheld
    );
}

#[sqlx::test(migrations = false)]
async fn a_tax_put_back_on_the_guide_that_became_the_first_is_one_line(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let split = case.split().await;
    let [_, second] = split.guides;
    case.docs.reverse(&split.payment).await;
    let payment = case.docs.settle(&case.title(second).await, 1, 0, 0).await;
    case.take_taxes_off(&split.raised).await;
    case.docs.reverse(&payment).await;

    case.set_taxes(&split.raised, vec![case.funrural.id()])
        .await
        .unwrap();

    assert_eq!(case.on_each_guide(&split.raised).await, [(second, E)]);
    assert_eq!(case.title(second).await.amount(), C + E);
    assert_eq!(parts_kept(&pool).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_split_purchase_changes_month_whole_when_no_guide_of_it_is_paid(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let split = case.split().await;
    let [first, second] = split.guides;
    case.docs.reverse(&split.payment).await;

    case.move_by_note(&split.raised, "2026-10-02").await;

    let figures = case.figures().await;
    let october = figures[2].0;
    assert_eq!(
        figures,
        [
            (first, 1, [E, E, E, 0], "reversed"),
            (second, 2, [C + PART, PART, PART, 0], "open"),
            (october, 1, [RAISED, 0, 0, 0], "open")
        ]
    );
    let moved = case.stored(&split.raised).await;
    assert_eq!(moved.competence().month(), month("2026-10-01"));
    assert_eq!(moved.withholdings()[0].by_guide(), [(None, RAISED)]);
    assert_eq!(parts_kept(&pool).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_whole_on_an_older_unpaid_guide_changes_month_like_a_split_one(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let moved = case.purchase_withholding("2026-09-05", E).await;
    case.purchase_withholding("2026-09-06", C).await;
    let first = case.month("2026-09-01").await.unwrap();
    let payment = case.docs.settle(&first, E + C, 0, 0).await;
    let entered = case.purchase_withholding("2026-09-07", C).await;
    let second = case.guide_kept(&entered).await.unwrap();
    case.docs.reverse(&payment).await;

    case.move_by_note(&moved, "2026-10-02").await;

    let figures = case.figures().await;
    let october = figures[2].0;
    assert_eq!(
        figures,
        [
            (first.id(), 1, [E + C, E, E, 0], "open"),
            (second, 2, [C, 0, 0, 0], "open"),
            (october, 1, [E, 0, 0, 0], "open")
        ]
    );
    let stored = case.stored(&moved).await;
    assert_eq!(stored.competence().month(), month("2026-10-01"));
    assert_eq!(stored.withholdings()[0].by_guide(), [(None, E)]);
}

#[sqlx::test(migrations = false)]
async fn the_recompute_releases_a_split_purchase_undone_while_its_month_was_closed(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let split = case.split().await;
    let [first, second] = split.guides;
    case.close("2026-09-01").await;
    case.leave(&split.raised).await.unwrap();
    reopen_october(&case).await;
    let before = case.figures().await;
    let paid = case.title(first).await;

    case.recompute(false).await;
    assert_eq!(case.figures().await, before);
    assert_eq!(
        case.pending_reason(&split.raised).await,
        "held_leaving_settled"
    );

    case.recompute(true).await;
    assert_eq!(
        case.figures().await,
        [
            (first, 1, [E, E, 0, E], "settled"),
            (second, 2, [C, 0, 0, 0], "open")
        ]
    );
    assert_eq!(case.title(first).await, paid);
    assert_eq!(case.on_each_guide(&split.raised).await, [(first, E)]);
    assert_eq!(
        case.tax_status(&split.raised).await,
        WithholdingStatus::Reverted
    );
    assert_eq!(
        case.stored(&split.raised).await.competence().pending(),
        None
    );
    assert_eq!(parts_kept(&pool).await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_recompute_takes_a_split_purchase_undone_off_every_unpaid_guide(pool: PgPool) {
    let case = Case::opening(&pool).await;
    let split = case.split().await;
    case.docs.reverse(&split.payment).await;
    case.close("2026-09-01").await;
    case.leave(&split.raised).await.unwrap();
    reopen_october(&case).await;

    case.recompute(false).await;

    assert_eq!(
        case.figures().await,
        [(split.guides[1], 1, [C, 0, 0, 0], "open")]
    );
    let undone = case.stored(&split.raised).await;
    assert_eq!(
        undone.withholdings()[0].status(),
        WithholdingStatus::Canceled
    );
    assert_eq!(undone.withholdings()[0].amount(), Some(RAISED));
    assert_eq!(parts_kept(&pool).await, 0);
}

async fn parts_kept(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM finance.purchase_withholding_parts")
        .fetch_one(pool)
        .await
        .unwrap()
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
    assert_eq!(parts_kept(&pool).await, 0);
}

#[path = "forced_month_tests.rs"]
mod forced_month;
