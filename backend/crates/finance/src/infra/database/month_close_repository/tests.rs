use shared_kernel::Caller;
use shared_kernel::events::ActionPerformed;
use sqlx::PgPool;

use super::*;
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::fixtures::{date, inbox};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::testing::migrate;
use crate::infra::database::unit_of_work::PgUnitOfWork;

const MONTH_CLOSE: &str = "INSERT INTO finance.month_closes
   (id, company_id, month, closed_by, closed_at, close_cause)
 VALUES ($1, $2, $3, gen_random_uuid(), now(), 'last_account')";
const REOPEN_MONTH: &str = "UPDATE finance.month_closes
 SET reopened_by = gen_random_uuid(), reopened_at = now(),
     reopen_reason = 'Nota de julho chegou atrasada.', reopen_cause = 'month_reopen'
 WHERE id = $1";

fn action(id: Uuid) -> ActionPerformed {
    ActionPerformed::new(&Caller::system(None), "finance.test", "account", id)
}

async fn month_close(pool: &PgPool, company_id: Uuid, month: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(MONTH_CLOSE)
        .bind(id)
        .bind(company_id)
        .bind(date(month))
        .execute(pool)
        .await
        .unwrap();
    id
}

async fn account(pool: &PgPool, company_id: Uuid, name: &str, opening_on: &str) -> Account {
    let account = Account::new(
        company_id,
        name,
        AccountKind::Cash,
        None,
        0,
        date(opening_on),
    )
    .unwrap();
    let mut changes = Changes::audited(action(account.id()));
    changes.accounts.push(Stored::New(account.clone()));
    assert!(
        PgUnitOfWork::new(pool.clone())
            .commit(changes)
            .await
            .unwrap()
    );
    account
}

#[sqlx::test(migrations = false)]
async fn the_closed_months_are_the_live_month_closes_among_those_asked(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    month_close(&pool, company_id, "2026-07-01").await;
    let reopened = month_close(&pool, company_id, "2026-08-01").await;
    sqlx::query(REOPEN_MONTH)
        .bind(reopened)
        .execute(&pool)
        .await
        .unwrap();
    month_close(&pool, company_id, "2026-09-01").await;
    month_close(&pool, Uuid::now_v7(), "2026-10-01").await;

    let closed = find_closed_months(
        &pool,
        company_id,
        &[
            date("2026-07-01"),
            date("2026-08-01"),
            date("2026-10-01"),
            date("2026-11-01"),
        ],
    )
    .await
    .unwrap();

    assert_eq!(closed, BTreeSet::from([date("2026-07-01")]));
    assert!(
        find_closed_months(&pool, company_id, &[])
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn the_record_reads_the_live_accounts_their_settings_and_the_closes_of_the_company(
    pool: PgPool,
) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let uow = PgUnitOfWork::new(pool.clone());
    let live = account(&pool, company_id, "Caixa", "2026-01-15").await;
    let gone = account(&pool, company_id, "Caixa antigo", "2026-01-01").await;
    let other = account(&pool, Uuid::now_v7(), "Outra", "2026-01-01").await;
    let category = Category::new(company_id, "Tarifas", CategoryKind::Expense).unwrap();
    let transaction = Transaction::new(TransactionDraft {
        company_id,
        account_id: gone.id(),
        direction: CashDirection::Out,
        amount: 500,
        occurred_on: date("2026-07-20"),
        description: "Tarifa",
        origin: TransactionOrigin::Manual(category.id()),
    })
    .unwrap();
    let mut changes = Changes::audited(action(transaction.id()));
    changes.categories.push(Stored::New(category));
    changes.transactions.push(Stored::New(transaction));
    assert!(uow.commit(changes).await.unwrap());
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(gone.id())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO finance.account_close_settings
           (account_id, company_id, statement_mode, first_close_month, version, updated_by,
            updated_at)
         VALUES ($1, $2, 'without_statement', '2026-07-01', 3, gen_random_uuid(), now())",
    )
    .bind(live.id())
    .bind(company_id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.account_period_closes
           (id, company_id, account_id, month, closed_by, closed_at, system_balance,
            compared_balance, compared_source, matched_lines)
         VALUES ($1, $2, $3, '2026-07-01', gen_random_uuid(), now(), 0, 0, 'counted', 0)",
    )
    .bind(Uuid::now_v7())
    .bind(company_id)
    .bind(live.id())
    .execute(&pool)
    .await
    .unwrap();
    let month = month_close(&pool, company_id, "2026-07-01").await;
    sqlx::query(REOPEN_MONTH)
        .bind(month)
        .execute(&pool)
        .await
        .unwrap();

    let record = PgMonthCloseRepository::new(pool.clone())
        .record(company_id, date("2026-07-01"))
        .await
        .unwrap();

    assert_eq!(record.accounts.len(), 1);
    assert!(
        record
            .accounts
            .iter()
            .all(|found| found.id != other.id() && found.id != gone.id())
    );
    let read = record
        .accounts
        .iter()
        .find(|found| found.id == live.id())
        .unwrap();
    assert_eq!(read.timeline.first_close_month, Some(date("2026-07-01")));
    assert_eq!(read.settings_version, 3);
    assert_eq!(read.mode, StatementMode::WithoutStatement);
    assert_eq!(read.last_closed_month, Some(date("2026-07-01")));
    assert!(!read.removed);
    assert_eq!(record.account_closes.len(), 1);
    assert!(record.account_closes[0].reopen.is_none());
    assert_eq!(record.month_closes.len(), 1);
    let reopen = record.month_closes[0].reopen.as_ref().unwrap();
    assert_eq!(reopen.reason, "Nota de julho chegou atrasada.");
    assert_eq!(record.month_closes[0].cause, MonthCloseCause::LastAccount);
}

#[sqlx::test(migrations = false)]
async fn a_mark_the_next_release_writes_is_read_back_and_leaves_only_with_the_company(
    pool: PgPool,
) {
    migrate(&pool).await;
    let (company_id, other) = (Uuid::now_v7(), Uuid::now_v7());
    let mut closes = Vec::new();
    for company in [company_id, other] {
        let close = month_close(&pool, company, "2026-07-01").await;
        closes.push(close);
        sqlx::query(
            "INSERT INTO finance.month_close_marks
               (id, company_id, month_close_id, month, kind, invoice_id, invoice_number,
                occurred_at)
             VALUES ($1, $2, $3, '2026-07-01', 'sefaz_cancellation', $1, 12, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company)
        .bind(close)
        .execute(&pool)
        .await
        .unwrap();
    }

    let record = PgMonthCloseRepository::new(pool.clone())
        .record(company_id, date("2026-07-01"))
        .await
        .unwrap();
    let marks: Vec<_> = record
        .live_marks()
        .map(|mark| (mark.month_close_id, mark.month, mark.invoice_number))
        .collect();
    assert_eq!(marks, [(closes[0], date("2026-07-01"), Some(12))]);

    let refused = sqlx::query("DELETE FROM finance.month_close_marks WHERE company_id = $1")
        .bind(company_id)
        .execute(&pool)
        .await;
    assert!(refused.is_err());
    PgCompanyDataRepository::new(pool.clone())
        .purge(
            company_id,
            &action(company_id),
            &inbox("finance.CompanyPurged"),
        )
        .await
        .unwrap();
    let left: Vec<Uuid> = sqlx::query_scalar("SELECT company_id FROM finance.month_close_marks")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(left, [other]);
}
