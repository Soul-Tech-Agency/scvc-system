//! What is left of the bill of an operation undone after a payment, in every query that adds what is
//! open: as today, and as a release that has `UNDONE_LEFT_ZERO_ACTIVE` on.
use chrono::{NaiveDate, Utc};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::cash_forecast_reader::OPEN_AMOUNTS;
use super::contract_advance_tests::{delivered, fixed_load, owed_on, purchase, test_changes};
use super::dashboard_chart_queries::{OPEN_BY_DUE, OPEN_BY_PARTNER, PAYABLE_BY_CATEGORY};
use super::dashboard_queries::{RECEIVING_CAPACITY_TOTALS, TITLE_TOTALS};
use super::document_tests::Docs;
use super::figure_rules::without_undone;
use super::shareholder_repository::TITLE_LINES;
use super::title_repository::{UNDONE_AMONG, filtered_sql};
use crate::application::repositories::traits::title_repository::TitleFilter;
use crate::application::repositories::traits::unit_of_work::Stored;
use crate::application::usecases::fixtures::date;

type Read = fn(&str) -> String;

const NO_ID: Option<Uuid> = None;
const NO_TEXT: Option<&str> = None;
const NO_DAY: Option<NaiveDate> = None;

async fn undone_among(docs: &Docs, company_id: Uuid, ids: &[Uuid]) -> Vec<Uuid> {
    sqlx::query_scalar(UNDONE_AMONG)
        .bind(company_id)
        .bind(ids)
        .fetch_all(&docs.pool)
        .await
        .unwrap()
}

async fn dashboard(docs: &Docs, read: Read) -> [i64; 6] {
    let company_id = docs.company_id();
    let today = date("2026-12-01");
    let totals: Vec<(String, i64, i64)> = sqlx::query_as(AssertSqlSafe(read(TITLE_TOTALS)))
        .bind(company_id)
        .bind(NO_DAY)
        .bind(today)
        .fetch_all(&docs.pool)
        .await
        .unwrap();
    let by_due: Vec<(String, String, Option<NaiveDate>, i32, i64)> =
        sqlx::query_as(AssertSqlSafe(read(OPEN_BY_DUE)))
            .bind(company_id)
            .bind(today)
            .bind(date("2027-12-01"))
            .fetch_all(&docs.pool)
            .await
            .unwrap();
    let by_partner: Vec<(Option<Uuid>, i64)> = sqlx::query_as(AssertSqlSafe(read(OPEN_BY_PARTNER)))
        .bind(company_id)
        .bind("payable")
        .fetch_all(&docs.pool)
        .await
        .unwrap();
    let by_category: Vec<(Uuid, String, i64)> =
        sqlx::query_as(AssertSqlSafe(read(PAYABLE_BY_CATEGORY)))
            .bind(company_id)
            .fetch_all(&docs.pool)
            .await
            .unwrap();
    let (capacity, ..): (i64, Vec<Uuid>, Vec<Uuid>, Vec<i64>) =
        sqlx::query_as(AssertSqlSafe(read(RECEIVING_CAPACITY_TOTALS)))
            .bind(company_id)
            .bind(Utc::now())
            .bind(Vec::<Uuid>::new())
            .bind(Vec::<Uuid>::new())
            .bind(Vec::<i64>::new())
            .bind(Some(0_i64))
            .fetch_one(&docs.pool)
            .await
            .unwrap();
    [
        totals.iter().map(|row| row.1).sum(),
        totals.iter().map(|row| row.2).sum(),
        by_due.iter().map(|row| row.4).sum(),
        by_partner.iter().map(|row| row.1).sum(),
        by_category.iter().map(|row| row.2).sum(),
        capacity,
    ]
}

async fn lists(docs: &Docs, read: Read) -> [i64; 5] {
    let company_id = docs.company_id();
    let forecast: Vec<(String, String, Option<NaiveDate>, i64)> =
        sqlx::query_as(AssertSqlSafe(read(OPEN_AMOUNTS)))
            .bind(company_id)
            .bind(date("2026-12-01"))
            .bind(date("2027-12-01"))
            .bind(true)
            .fetch_all(&docs.pool)
            .await
            .unwrap();
    let position: i64 = sqlx::query_scalar(AssertSqlSafe(read(&format!(
        "{TITLE_LINES} SELECT COALESCE(SUM(open_amount), 0)::bigint FROM lines"
    ))))
    .bind(company_id)
    .bind(vec![docs.kit.supplier])
    .fetch_one(&docs.pool)
    .await
    .unwrap();
    let list = filtered_sql(
        &TitleFilter::default(),
        " SELECT count(*), COALESCE(SUM(owed_amount), 0)::bigint,
                 COALESCE(SUM(owed_overdue), 0)::bigint FROM filtered",
        13,
    );
    let (count, open, overdue): (i64, i64, i64) = sqlx::query_as(AssertSqlSafe(read(&list)))
        .bind(company_id)
        .bind(NO_TEXT)
        .bind(NO_ID)
        .bind(NO_ID)
        .bind(NO_TEXT)
        .bind(NO_ID)
        .bind(NO_DAY)
        .bind(NO_DAY)
        .bind(date("2026-12-01"))
        .bind("open")
        .bind(NO_ID)
        .bind(NO_ID)
        .fetch_one(&docs.pool)
        .await
        .unwrap();
    [
        forecast.iter().map(|row| row.3).sum(),
        position,
        count,
        open,
        overdue,
    ]
}

/// A bill of 1.000,00 of a purchase undone after 400,00 were paid.
async fn undone_bill(docs: &Docs) -> Uuid {
    let bill = owed_on(docs, &purchase(docs).await, "2026-10-10").await;
    docs.settle(&bill, 40_000, 0, 0).await;
    sqlx::query("UPDATE finance.purchases SET status = 'reverted' WHERE id = $1")
        .bind(bill.origin().id())
        .execute(&docs.pool)
        .await
        .unwrap();
    bill.id()
}

#[sqlx::test(migrations = false)]
async fn what_is_left_of_an_undone_bill_leaves_every_total_and_the_bill_stays_listed(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    undone_bill(&docs).await;
    docs.title().await;
    let as_it_is: Read = |sql| sql.to_string();

    assert_eq!(
        dashboard(&docs, as_it_is).await,
        [160_000, 160_000, 160_000, 160_000, 160_000, -60_000]
    );
    assert_eq!(
        dashboard(&docs, without_undone).await,
        [100_000, 100_000, 100_000, 100_000, 100_000, 0]
    );
    assert_eq!(
        lists(&docs, as_it_is).await,
        [160_000, 160_000, 2, 160_000, 160_000]
    );
    assert_eq!(
        lists(&docs, without_undone).await,
        [100_000, 100_000, 2, 100_000, 100_000]
    );
}

#[sqlx::test(migrations = false)]
async fn a_bill_owed_to_who_paid_it_and_another_companys_are_not_undone_bills(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let bill = undone_bill(&docs).await;
    let standing = docs.title().await;
    docs.settle(&standing, 40_000, 0, 0).await;

    let ids = [bill, standing.id()];
    assert_eq!(undone_among(&docs, docs.company_id(), &ids).await, [bill]);
    assert!(undone_among(&docs, Uuid::now_v7(), &ids).await.is_empty());

    sqlx::query(
        "INSERT INTO finance.title_reimbursements
           (id, company_id, title_id, installment_number, partner_id, paid_on, created_at)
         VALUES ($1, $2, $3, 1, $4, '2026-10-20', now())",
    )
    .bind(Uuid::now_v7())
    .bind(docs.company_id())
    .bind(bill)
    .bind(docs.kit.producer)
    .execute(&docs.pool)
    .await
    .unwrap();
    assert!(
        undone_among(&docs, docs.company_id(), &ids)
            .await
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn a_fixations_bill_is_undone_only_when_every_load_it_priced_is(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (contract, first) = fixed_load(&docs).await;
    let second = docs.kit.sale(docs.kit.buyer, 40, "2026-03-11T15:00:00Z");
    let mut changes = test_changes(&docs);
    changes.sales.push(Stored::New(second.clone()));
    let work = &docs.repositories.unit_of_work;
    work.commit(changes).await.unwrap();
    for load in [&first, &second] {
        Box::pin(delivered(&docs, &contract, load)).await;
    }
    let bill: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.titles WHERE company_id = $1 AND origin = 'fixation'",
    )
    .bind(docs.company_id())
    .fetch_one(&docs.pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE finance.installments SET settled = 1000 WHERE title_id = $1 AND number = 1",
    )
    .bind(bill)
    .execute(&docs.pool)
    .await
    .unwrap();

    let mut found = Vec::new();
    for load in [&first, &second] {
        sqlx::query("UPDATE finance.sales SET status = 'reverted' WHERE id = $1")
            .bind(load.id())
            .execute(&docs.pool)
            .await
            .unwrap();
        found.push(undone_among(&docs, docs.company_id(), &[bill]).await);
    }

    assert_eq!(found, [vec![], vec![bill]]);
}
