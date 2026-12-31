use shared_kernel::Caller;
use shared_kernel::events::{ActionPerformed, BalanceChange, MovementRegistered};
use shared_kernel::value_objects::MovementKind;
use sqlx::PgPool;

use super::*;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::fixtures::{Kit, date, inbox, moment, sacks};
use crate::application::usecases::movement::apply::{ApplyMovementRequest, ApplyMovementUseCase};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;
use crate::infra::database::repositories;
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
async fn with_the_stock_lock_on_a_closed_month_is_answered(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let july = date("2026-07-01");
    month_close(&pool, company_id, "2026-07-01").await;

    let closed = closed_months_under(true, &pool, company_id, &[july])
        .await
        .unwrap();

    assert_eq!(closed, BTreeSet::from([july]));
}

#[sqlx::test(migrations = false)]
async fn with_the_stock_lock_off_no_closed_month_is_answered(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    month_close(&pool, company_id, "2026-07-01").await;

    let closed = closed_months_under(false, &pool, company_id, &[date("2026-07-01")])
        .await
        .unwrap();

    assert!(closed.is_empty());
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
async fn a_ticket_that_left_before_the_close_still_brings_its_whole_sale_or_withdrawal(
    pool: PgPool,
) {
    migrate(&pool).await;
    let kit = Kit::new();
    kit.settings(Some(350));
    month_close(&pool, kit.company_id, "2026-07-01").await;
    let usecase = ApplyMovementUseCase::new(repositories(&pool), kit.ports.clone());

    for owner_id in [None, Some(kit.producer)] {
        let exit = MovementRegistered {
            origin: None,
            grain_debt_action_id: None,
            price_per_sack: None,
            due_on: None,
            residue_of_ticket_id: None,
            reverses_transfer_purpose: None,
            actor_user_id: None,
            covered_quantity: None,
            movement_id: Uuid::now_v7(),
            company_id: kit.company_id,
            product_id: kit.soybean.id,
            category: "grain".to_string(),
            kind: MovementKind::Exit,
            transfer_purpose: None,
            counterparty_id: owner_id.is_none().then_some(kit.buyer),
            source_ticket_id: Some(Uuid::now_v7()),
            input_purchase_id: None,
            purchase_id: None,
            reverses_id: None,
            occurred_at: moment("2026-07-31T23:00:00-03:00"),
            changes: vec![BalanceChange {
                company_id: kit.company_id,
                product_id: kit.soybean.id,
                owner_id,
                harvest_id: Some(kit.harvest.id),
                delta: -sacks(300),
            }],
        };
        usecase
            .handle(
                &kit.system(),
                ApplyMovementRequest {
                    movement: exit,
                    inbox: inbox("finance.MovementRegistered"),
                },
            )
            .await
            .unwrap();
    }

    let written: Vec<(NaiveDate, i64)> = sqlx::query_as(
        "SELECT sold_on, quantity FROM finance.sales
         UNION ALL SELECT withdrawn_on, quantity FROM finance.withdrawals",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(written, [(date("2026-07-31"), sacks(300)); 2]);
}
