use std::time::Duration;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::period_lock::{hold_periods, share_periods};
use shared_kernel::{Caller, RepositoryError};
use sqlx::{Connection, PgPool};
use uuid::Uuid;

use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::unit_of_work::{
    Changes, Stored, UnitOfWork, closed_period_of,
};
use crate::application::usecases::fixtures::{date, inbox};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::period_touch::ClosedPeriod;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::testing::migrate;
use crate::infra::database::unit_of_work::PgUnitOfWork;

const PERIOD_CLOSED: &str = "SC001";
const GUARD_MISUSE: &str = "SC002";

fn action(id: Uuid) -> ActionPerformed {
    ActionPerformed::new(&Caller::system(None), "finance.test", "transaction", id)
}

struct Pg {
    pool: PgPool,
    uow: PgUnitOfWork,
    company_id: Uuid,
    account: Account,
    category: Category,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let company_id = Uuid::now_v7();
        let account = Account::new(
            company_id,
            "Caixa",
            AccountKind::Cash,
            None,
            10_000,
            date("2026-01-01"),
        )
        .unwrap();
        let category = Category::new(company_id, "Energia", CategoryKind::Expense).unwrap();
        let uow = PgUnitOfWork::new(pool.clone());
        let mut changes = Changes::audited(action(account.id()));
        changes.accounts.push(Stored::New(account.clone()));
        changes.categories.push(Stored::New(category.clone()));
        assert!(uow.commit(changes).await.unwrap());
        Self {
            pool: pool.clone(),
            uow,
            company_id,
            account,
            category,
        }
    }

    fn transaction(&self, occurred_on: &str) -> Transaction {
        Transaction::new(TransactionDraft {
            company_id: self.company_id,
            account_id: self.account.id(),
            direction: CashDirection::Out,
            amount: 1_000,
            occurred_on: date(occurred_on),
            description: "Conta de luz",
            origin: TransactionOrigin::Manual(self.category.id()),
        })
        .unwrap()
    }

    async fn commit_transaction(
        &self,
        change: Stored<Transaction>,
    ) -> Result<bool, RepositoryError> {
        let mut changes = Changes::audited(action(change.entity().id()));
        changes.transactions.push(change);
        self.uow.commit(changes).await
    }

    async fn stored(&self, occurred_on: &str) -> Transaction {
        let transaction = self.transaction(occurred_on);
        self.commit_transaction(Stored::New(transaction.clone()))
            .await
            .unwrap();
        transaction
    }

    async fn close(&self, month: &str) {
        sqlx::query(CLOSE)
            .bind(Uuid::now_v7())
            .bind(self.company_id)
            .bind(self.account.id())
            .bind(date(month))
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn count(&self) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM finance.transactions WHERE company_id = $1 AND deleted_at IS NULL",
        )
        .bind(self.company_id)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn raw_insert(&self, occurred_on: &str) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO finance.transactions
               (id, company_id, account_id, direction, amount, occurred_on, description, origin,
                origin_id, category_id, created_at)
             VALUES (gen_random_uuid(), $1, $2, 'out', 1000, $3, 'Conta de luz', 'manual', NULL,
                     $4, now())",
        )
        .bind(self.company_id)
        .bind(self.account.id())
        .bind(date(occurred_on))
        .bind(self.category.id())
        .execute(&self.pool)
        .await
        .map(drop)
    }

    async fn raw(&self, sql: &str, id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query(sqlx::AssertSqlSafe(sql.to_string()))
            .bind(id)
            .execute(&self.pool)
            .await
            .map(drop)
    }
}

const CLOSE: &str = "INSERT INTO finance.account_period_closes
   (id, company_id, account_id, month, closed_by, closed_at, system_balance, compared_balance,
    compared_source, matched_lines)
 VALUES ($1, $2, $3, $4, gen_random_uuid(), now(), 0, 0, 'counted', 0)";

fn sqlstate(result: Result<(), sqlx::Error>) -> Option<String> {
    result
        .err()?
        .as_database_error()
        .and_then(|error| error.code())
        .map(|code| code.into_owned())
}

fn closed(error: RepositoryError) -> ClosedPeriod {
    closed_period_of(&error).unwrap_or_else(|| panic!("not a closed period: {error:?}"))
}

async fn wait_for_a_lock(pool: &PgPool) {
    for _ in 0..500 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting > 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("nothing waited for the lock");
}

#[sqlx::test(migrations = false)]
async fn the_sql_period_key_is_the_kernel_s(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::parse_str("0190A1B2-C3D4-7E5F-8A9B-0C1D2E3F4A5B").unwrap();
    for month in ["2026-01-01", "2026-12-01", "2027-01-01", "2026-10-31"] {
        let sql: String = sqlx::query_scalar("SELECT finance.period_key($1, $2)")
            .bind(company_id)
            .bind(date(month))
            .fetch_one(&pool)
            .await
            .unwrap();

        assert_eq!(
            sql,
            shared_kernel::period_lock::period_key(company_id, date(month)),
            "{month}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_unit_of_work_refuses_a_new_transaction_in_a_closed_month(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.close("2026-10-01").await;

    let refused = pg
        .commit_transaction(Stored::New(pg.transaction("2026-10-15")))
        .await
        .unwrap_err();

    assert_eq!(
        closed(refused),
        ClosedPeriod {
            account_id: pg.account.id(),
            month: date("2026-10-01")
        }
    );
    assert_eq!(pg.count().await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_unit_of_work_refuses_a_date_before_the_first_closed_month(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.close("2026-10-01").await;

    let refused = pg
        .commit_transaction(Stored::New(pg.transaction("2026-08-15")))
        .await
        .unwrap_err();

    assert_eq!(closed(refused).month, date("2026-08-01"));
    assert_eq!(pg.count().await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_unit_of_work_lets_a_month_after_the_horizon_through(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.close("2026-10-01").await;

    pg.stored("2026-11-01").await;

    assert_eq!(pg.count().await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_unit_of_work_refuses_moving_a_transaction_out_of_a_closed_month(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let stored = pg.stored("2026-10-10").await;
    pg.close("2026-10-01").await;
    let mut moved = stored.clone();
    moved
        .correct(
            crate::enterprise::entities::transaction::TransactionCorrection {
                account_id: pg.account.id(),
                amount: 1_000,
                occurred_on: date("2026-11-10"),
                description: "Conta de luz",
                category_id: pg.category.id(),
                planting_id: None,
            },
        )
        .unwrap();

    let refused = pg
        .commit_transaction(Stored::Changed(moved))
        .await
        .unwrap_err();

    assert_eq!(closed(refused).month, date("2026-10-01"));
    let on: NaiveDate =
        sqlx::query_scalar("SELECT occurred_on FROM finance.transactions WHERE id = $1")
            .bind(stored.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(on, date("2026-10-10"));
}

#[sqlx::test(migrations = false)]
async fn the_unit_of_work_refuses_an_opening_change_of_a_closed_account(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.close("2026-10-01").await;
    let mut account = pg.account.clone();
    account
        .reshape(AccountKind::Cash, None, 20_000, account.opening_on())
        .unwrap();
    let mut changes = Changes::audited(action(account.id()));
    changes.accounts.push(Stored::Changed(account));

    let refused = pg.uow.commit(changes).await.unwrap_err();

    assert_eq!(
        closed(refused),
        ClosedPeriod {
            account_id: pg.account.id(),
            month: date("2026-10-01")
        }
    );
}

#[sqlx::test(migrations = false)]
async fn the_trigger_refuses_a_raw_insert_in_a_closed_month(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.close("2026-10-01").await;

    let refused = pg.raw_insert("2026-09-30").await;

    let error = refused.unwrap_err();
    let database = error.as_database_error().unwrap();
    assert_eq!(database.code().as_deref(), Some(PERIOD_CLOSED));
    let detail = database
        .try_downcast_ref::<sqlx::postgres::PgDatabaseError>()
        .and_then(|error| error.detail())
        .map(str::to_string);
    assert_eq!(detail, Some(format!("account:{}:2026-09", pg.account.id())));
}

#[sqlx::test(migrations = false)]
async fn the_trigger_refuses_raw_updates_and_deletes_of_a_closed_month(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let inside = pg.stored("2026-10-10").await;
    let outside = pg.stored("2026-11-10").await;
    pg.close("2026-10-01").await;

    for (sql, id) in [
        (
            "UPDATE finance.transactions SET amount = amount + 1 WHERE id = $1",
            inside.id(),
        ),
        (
            "UPDATE finance.transactions SET occurred_on = '2026-11-01' WHERE id = $1",
            inside.id(),
        ),
        (
            "UPDATE finance.transactions SET occurred_on = '2026-10-31' WHERE id = $1",
            outside.id(),
        ),
        (
            "UPDATE finance.transactions SET deleted_at = now() WHERE id = $1",
            inside.id(),
        ),
        (
            "UPDATE finance.transactions SET category_id = NULL WHERE id = $1",
            inside.id(),
        ),
        (
            "UPDATE finance.transactions SET planting_id = gen_random_uuid() WHERE id = $1",
            inside.id(),
        ),
        (
            "DELETE FROM finance.transactions WHERE id = $1",
            inside.id(),
        ),
    ] {
        assert_eq!(
            sqlstate(pg.raw(sql, id).await).as_deref(),
            Some(PERIOD_CLOSED),
            "{sql}"
        );
    }
    assert_eq!(pg.count().await, 2);
}

#[sqlx::test(migrations = false)]
async fn the_trigger_lets_the_description_and_an_open_month_change(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let inside = pg.stored("2026-10-10").await;
    let outside = pg.stored("2026-11-10").await;
    pg.close("2026-10-01").await;

    pg.raw(
        "UPDATE finance.transactions SET description = 'Luz da sede' WHERE id = $1",
        inside.id(),
    )
    .await
    .unwrap();
    pg.raw(
        "UPDATE finance.transactions SET amount = 2000, occurred_on = '2026-11-20' WHERE id = $1",
        outside.id(),
    )
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_reopened_close_locks_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.close("2026-10-01").await;
    sqlx::query(
        "UPDATE finance.account_period_closes
         SET reopened_by = gen_random_uuid(), reopened_at = now(),
             reopen_reason = 'Lançamento esquecido', reopen_cause = 'account'
         WHERE account_id = $1",
    )
    .bind(pg.account.id())
    .execute(&pool)
    .await
    .unwrap();

    pg.stored("2026-10-15").await;

    assert_eq!(pg.count().await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_trigger_refuses_truncate(pool: PgPool) {
    let pg = Pg::new(&pool).await;

    let refused = sqlx::query("TRUNCATE finance.transactions CASCADE")
        .execute(&pg.pool)
        .await
        .map(drop);

    assert_eq!(sqlstate(refused).as_deref(), Some(GUARD_MISUSE));
}

#[sqlx::test(migrations = false)]
async fn the_purge_setting_of_another_company_or_transaction_opens_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let inside = pg.stored("2026-10-10").await;
    pg.close("2026-10-01").await;
    let mut conn = pool.acquire().await.unwrap();
    sqlx::query("SELECT set_config('finance.purging_company', $1 || ':1', false)")
        .bind(pg.company_id.to_string())
        .execute(&mut *conn)
        .await
        .unwrap();
    let stale = sqlx::query("DELETE FROM finance.transactions WHERE id = $1")
        .bind(inside.id())
        .execute(&mut *conn)
        .await
        .map(drop);
    assert_eq!(sqlstate(stale).as_deref(), Some(PERIOD_CLOSED));

    let mut tx = conn.begin().await.unwrap();
    sqlx::query("SELECT set_config('finance.purging_company', $1 || ':' || txid_current(), true)")
        .bind(Uuid::now_v7().to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    let other = sqlx::query("DELETE FROM finance.transactions WHERE id = $1")
        .bind(inside.id())
        .execute(&mut *tx)
        .await
        .map(drop);
    assert_eq!(sqlstate(other).as_deref(), Some(PERIOD_CLOSED));
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_deletes_a_company_with_closes(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.stored("2026-10-10").await;
    pg.close("2026-10-01").await;

    let purged = PgCompanyDataRepository::new(pool.clone())
        .purge(
            pg.company_id,
            &action(pg.company_id),
            &inbox("finance.company_purged"),
        )
        .await
        .unwrap();

    assert!(purged);
    for table in ["transactions", "account_period_closes", "accounts"] {
        let left: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM finance.{table} WHERE company_id = $1"
        )))
        .bind(pg.company_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(left, 0, "{table}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_account_trigger_refuses_a_raw_opening_change_and_lets_the_name_change(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.close("2026-10-01").await;

    for sql in [
        "UPDATE finance.accounts SET opening_balance = opening_balance + 1 WHERE id = $1",
        "UPDATE finance.accounts SET opening_on = '2026-02-01' WHERE id = $1",
    ] {
        assert_eq!(
            sqlstate(pg.raw(sql, pg.account.id()).await).as_deref(),
            Some(PERIOD_CLOSED),
            "{sql}"
        );
    }
    pg.raw(
        "UPDATE finance.accounts SET name = 'Caixa da loja' WHERE id = $1",
        pg.account.id(),
    )
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn an_account_with_a_close_is_never_purged(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.close("2026-10-01").await;
    let mut changes = Changes::audited(action(pg.account.id()));
    changes.purged_accounts.push(pg.account.clone());

    let refused = pg.uow.commit(changes).await.unwrap_err();

    assert!(
        matches!(refused, RepositoryError::Conflict(_)),
        "{refused:?}"
    );
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.accounts WHERE id = $1")
        .bind(pg.account.id())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 1);
}

#[sqlx::test(migrations = false)]
async fn a_trigger_refusal_reaches_the_unit_of_work_as_a_closed_period(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let mut closer = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.accounts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(pg.account.id())
        .execute(&mut *closer)
        .await
        .unwrap();
    sqlx::query(CLOSE)
        .bind(Uuid::now_v7())
        .bind(pg.company_id)
        .bind(pg.account.id())
        .bind(date("2026-10-01"))
        .execute(&mut *closer)
        .await
        .unwrap();
    let uow = PgUnitOfWork::new(pool.clone());
    let transaction = pg.transaction("2026-08-10");
    let write = tokio::spawn(async move {
        let mut changes = Changes::audited(action(transaction.id()));
        changes.transactions.push(Stored::New(transaction));
        uow.commit(changes).await
    });
    wait_for_a_lock(&pool).await;
    closer.commit().await.unwrap();

    let refused = write.await.unwrap().unwrap_err();

    assert_eq!(
        closed(refused),
        ClosedPeriod {
            account_id: pg.account.id(),
            month: date("2026-08-01")
        }
    );
    assert_eq!(pg.count().await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_close_waits_for_a_writer_holding_the_key_and_then_sees_its_row(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let month = date("2026-10-01");
    let mut writer = pool.begin().await.unwrap();
    share_periods(&mut writer, &[(pg.company_id, month)])
        .await
        .unwrap();
    let transaction = pg.transaction("2026-10-10");
    sqlx::query(
        "INSERT INTO finance.transactions
           (id, company_id, account_id, direction, amount, occurred_on, description, origin,
            origin_id, category_id, created_at)
         VALUES ($1, $2, $3, 'out', 1000, $4, 'Conta de luz', 'manual', NULL, $5, now())",
    )
    .bind(transaction.id())
    .bind(pg.company_id)
    .bind(pg.account.id())
    .bind(transaction.occurred_on())
    .bind(pg.category.id())
    .execute(&mut *writer)
    .await
    .unwrap();
    let (company_id, account_id, closing) = (pg.company_id, pg.account.id(), pool.clone());
    let close = tokio::spawn(async move {
        let mut tx = closing.begin().await.unwrap();
        hold_periods(&mut tx, &[(company_id, month)]).await.unwrap();
        let seen: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.transactions WHERE account_id = $1 AND deleted_at IS NULL",
        )
        .bind(account_id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        seen
    });
    wait_for_a_lock(&pool).await;
    writer.commit().await.unwrap();

    assert_eq!(close.await.unwrap(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_writer_waits_for_a_close_holding_the_key_and_then_refuses(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let month = date("2026-10-01");
    let mut closer = pool.begin().await.unwrap();
    hold_periods(&mut closer, &[(pg.company_id, month)])
        .await
        .unwrap();
    sqlx::query(CLOSE)
        .bind(Uuid::now_v7())
        .bind(pg.company_id)
        .bind(pg.account.id())
        .bind(month)
        .execute(&mut *closer)
        .await
        .unwrap();
    let uow = PgUnitOfWork::new(pool.clone());
    let transaction = pg.transaction("2026-10-20");
    let write = tokio::spawn(async move {
        let mut changes = Changes::audited(action(transaction.id()));
        changes.transactions.push(Stored::New(transaction));
        uow.commit(changes).await
    });
    wait_for_a_lock(&pool).await;
    closer.commit().await.unwrap();

    let refused = write.await.unwrap().unwrap_err();

    assert_eq!(closed(refused).month, month);
    assert_eq!(pg.count().await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_late_key_against_a_closer_waiting_for_the_account_ends_one_of_them(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let month = date("2026-10-01");
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.accounts WHERE id = $1 FOR SHARE")
        .bind(pg.account.id())
        .execute(&mut *writer)
        .await
        .unwrap();
    let mut closer = pool.begin().await.unwrap();
    hold_periods(&mut closer, &[(pg.company_id, month)])
        .await
        .unwrap();
    let (company_id, account_id, category_id) = (pg.company_id, pg.account.id(), pg.category.id());
    let write = tokio::spawn(async move {
        let inserted = sqlx::query(
            "INSERT INTO finance.transactions
               (id, company_id, account_id, direction, amount, occurred_on, description, origin,
                origin_id, category_id, created_at)
             VALUES (gen_random_uuid(), $1, $2, 'out', 1000, '2026-10-05', 'Conta de luz',
                     'manual', NULL, $3, now())",
        )
        .bind(company_id)
        .bind(account_id)
        .bind(category_id)
        .execute(&mut *writer)
        .await;
        match inserted {
            Ok(_) => writer.commit().await.map(drop),
            Err(error) => Err(error),
        }
    });
    wait_for_a_lock(&pool).await;
    let close = async {
        sqlx::query("SELECT id FROM finance.accounts WHERE id = $1 FOR NO KEY UPDATE")
            .bind(account_id)
            .execute(&mut *closer)
            .await?;
        sqlx::query(CLOSE)
            .bind(Uuid::now_v7())
            .bind(company_id)
            .bind(account_id)
            .bind(month)
            .execute(&mut *closer)
            .await?;
        closer.commit().await
    }
    .await;
    let written = write.await.unwrap();

    let failures: Vec<String> = [written.err(), close.err()]
        .into_iter()
        .flatten()
        .filter_map(|error| {
            error
                .as_database_error()
                .and_then(|database| database.code())
                .map(|code| code.into_owned())
        })
        .collect();
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(
        ["40P01", "55P03", PERIOD_CLOSED].contains(&failures[0].as_str()),
        "{failures:?}"
    );
    let closes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.account_period_closes WHERE account_id = $1",
    )
    .bind(account_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let written: i64 = pg.count().await;
    assert_eq!(closes + written, 1);
}

#[sqlx::test(migrations = false)]
async fn the_guard_migrations_revert_and_apply_again(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.close("2026-10-01").await;
    let mut conn = pool.acquire().await.unwrap();
    for sql in [
        include_str!("../../../migrations/20261219100500_add_accounts_period_guard.down.sql"),
        include_str!("../../../migrations/20261219100400_add_transactions_period_guard.down.sql"),
        include_str!("../../../migrations/20261219100300_add_period_key_function.down.sql"),
    ] {
        let mut tx = conn.begin().await.unwrap();
        sqlx::raw_sql(sql).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
    }
    pg.raw_insert("2026-10-05").await.unwrap();

    for sql in [
        include_str!("../../../migrations/20261219100300_add_period_key_function.up.sql"),
        include_str!("../../../migrations/20261219100400_add_transactions_period_guard.up.sql"),
        include_str!("../../../migrations/20261219100500_add_accounts_period_guard.up.sql"),
    ] {
        let mut tx = conn.begin().await.unwrap();
        sqlx::raw_sql(sql).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
    }

    assert_eq!(pg.count().await, 1);
    let refused = pg
        .raw(
            "UPDATE finance.transactions SET amount = 5 WHERE company_id = $1",
            pg.company_id,
        )
        .await;
    assert_eq!(sqlstate(refused).as_deref(), Some(PERIOD_CLOSED));
}

#[test]
fn no_migration_after_the_closes_writes_transactions_or_accounts() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let mut later: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .filter(|name| name.ends_with(".up.sql") && name.as_str() > "20261219100100")
        .collect();
    later.sort();
    assert!(!later.is_empty());
    for name in later {
        let text = std::fs::read_to_string(dir.join(&name)).unwrap();
        let squashed = text.split_whitespace().collect::<Vec<_>>().join(" ");
        for write in [
            "INSERT INTO finance.transactions",
            "UPDATE finance.transactions",
            "DELETE FROM finance.transactions",
            "INSERT INTO finance.accounts",
            "UPDATE finance.accounts",
            "DELETE FROM finance.accounts",
        ] {
            assert!(!squashed.contains(write), "{name}: {write}");
        }
    }
}

#[test]
fn only_the_company_purge_sets_a_finance_setting_and_nothing_disables_a_trigger() {
    fn visit(dir: &std::path::Path, hits: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, hits);
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if !name.ends_with(".rs") || name.ends_with("tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let code = text.split("#[cfg(test)]").next().unwrap_or_default();
            for needle in [
                "set_config('finance.",
                "DISABLE TRIGGER",
                "session_replication_role",
            ] {
                if code.contains(needle) {
                    hits.push(format!("{name}: {needle}"));
                }
            }
        }
    }
    let mut hits = Vec::new();
    visit(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut hits,
    );
    assert_eq!(hits, ["company_data_repository.rs: set_config('finance."]);
}

#[test]
fn every_delete_of_the_closes_runs_in_the_authorized_purge() {
    let source = include_str!("company_data_repository.rs");
    let purge = source.split("async fn purge(").nth(1).unwrap();
    let authorize = purge.find("authorize_purge(&mut tx, company_id)").unwrap();
    let deletes = purge.find("for statement in PURGE_ORDER").unwrap();
    assert!(authorize < deletes);
    let order = source.split("const PURGE_ORDER").nth(1).unwrap();
    let closes = order
        .find("DELETE FROM finance.account_period_closes")
        .unwrap();
    let transactions = order.find("DELETE FROM finance.transactions").unwrap();
    let accounts = order.find("DELETE FROM finance.accounts").unwrap();
    assert!(closes < transactions && transactions < accounts);
}

impl Pg {
    async fn another_account(&self) -> Account {
        let account = Account::new(
            self.company_id,
            "Banco",
            AccountKind::Cash,
            None,
            0,
            date("2026-01-01"),
        )
        .unwrap();
        let mut changes = Changes::audited(action(account.id()));
        changes.accounts.push(Stored::New(account.clone()));
        assert!(self.uow.commit(changes).await.unwrap());
        account
    }

    fn on(&self, account: &Account, occurred_on: &str) -> Transaction {
        Transaction::new(TransactionDraft {
            company_id: self.company_id,
            account_id: account.id(),
            direction: CashDirection::Out,
            amount: 500,
            occurred_on: date(occurred_on),
            description: "Tarifa",
            origin: TransactionOrigin::Manual(self.category.id()),
        })
        .unwrap()
    }

    async fn events(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM outbox.events")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn reopen(&self) {
        sqlx::query(
            "UPDATE finance.account_period_closes
             SET reopened_by = gen_random_uuid(), reopened_at = now(),
                 reopen_reason = 'Lançamento esquecido', reopen_cause = 'account'
             WHERE account_id = $1",
        )
        .bind(self.account.id())
        .execute(&self.pool)
        .await
        .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn the_trigger_checks_both_accounts_when_a_row_changes_account(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let other = pg.another_account().await;
    let from_open = pg.on(&other, "2026-10-10");
    let from_closed = pg.on(&pg.account, "2026-10-12");
    for transaction in [&from_open, &from_closed] {
        pg.commit_transaction(Stored::New(transaction.clone()))
            .await
            .unwrap();
    }
    pg.close("2026-10-01").await;

    let into_closed = sqlx::query("UPDATE finance.transactions SET account_id = $2 WHERE id = $1")
        .bind(from_open.id())
        .bind(pg.account.id())
        .execute(&pool)
        .await
        .map(drop);
    let out_of_closed =
        sqlx::query("UPDATE finance.transactions SET account_id = $2 WHERE id = $1")
            .bind(from_closed.id())
            .bind(other.id())
            .execute(&pool)
            .await
            .map(drop);

    assert_eq!(sqlstate(into_closed).as_deref(), Some(PERIOD_CLOSED));
    assert_eq!(sqlstate(out_of_closed).as_deref(), Some(PERIOD_CLOSED));
    pg.commit_transaction(Stored::New(pg.on(&other, "2026-10-20")))
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_unit_of_work_writes_nothing_when_one_of_two_rows_is_in_a_closed_month(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let other = pg.another_account().await;
    pg.close("2026-10-01").await;
    let events = pg.events().await;
    let mut changes = Changes::audited(action(Uuid::now_v7()));
    changes
        .transactions
        .push(Stored::New(pg.on(&other, "2026-10-10")));
    changes
        .transactions
        .push(Stored::New(pg.on(&pg.account, "2026-10-10")));

    let refused = pg.uow.commit(changes).await.unwrap_err();

    assert_eq!(closed(refused).account_id, pg.account.id());
    assert_eq!(pg.count().await, 0);
    assert_eq!(pg.events().await, events);
}

#[sqlx::test(migrations = false)]
async fn the_unit_of_work_refuses_moving_a_transaction_into_a_closed_month(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let stored = pg.stored("2026-11-10").await;
    pg.close("2026-10-01").await;
    let mut moved = stored.clone();
    moved
        .correct(
            crate::enterprise::entities::transaction::TransactionCorrection {
                account_id: pg.account.id(),
                amount: 1_000,
                occurred_on: date("2026-10-20"),
                description: "Conta de luz",
                category_id: pg.category.id(),
                planting_id: None,
            },
        )
        .unwrap();

    let refused = pg
        .commit_transaction(Stored::Changed(moved))
        .await
        .unwrap_err();

    assert_eq!(closed(refused).month, date("2026-10-01"));
    let on: NaiveDate =
        sqlx::query_scalar("SELECT occurred_on FROM finance.transactions WHERE id = $1")
            .bind(stored.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(on, date("2026-11-10"));
}

#[sqlx::test(migrations = false)]
async fn a_reopen_frees_the_writes_and_the_opening_of_the_account(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.close("2026-10-01").await;
    let opening = "UPDATE finance.accounts SET opening_balance = 77 WHERE id = $1";
    assert_eq!(
        sqlstate(pg.raw(opening, pg.account.id()).await).as_deref(),
        Some(PERIOD_CLOSED)
    );
    assert!(
        pg.commit_transaction(Stored::New(pg.transaction("2026-10-05")))
            .await
            .is_err()
    );

    pg.reopen().await;

    pg.raw(opening, pg.account.id()).await.unwrap();
    pg.commit_transaction(Stored::New(pg.transaction("2026-10-05")))
        .await
        .unwrap();
    assert_eq!(pg.count().await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_commit_waits_for_the_key_of_the_month_a_row_leaves_and_then_sees_the_close(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let stored = pg.stored("2026-10-10").await;
    let mut holder = pool.begin().await.unwrap();
    hold_periods(&mut holder, &[(pg.company_id, date("2026-10-01"))])
        .await
        .unwrap();
    let mut moved = stored.clone();
    moved
        .correct(
            crate::enterprise::entities::transaction::TransactionCorrection {
                account_id: pg.account.id(),
                amount: 1_000,
                occurred_on: date("2026-11-10"),
                description: "Conta de luz",
                category_id: pg.category.id(),
                planting_id: None,
            },
        )
        .unwrap();
    let uow = PgUnitOfWork::new(pool.clone());
    let write = tokio::spawn(async move {
        let mut changes = Changes::audited(action(moved.id()));
        changes.transactions.push(Stored::Changed(moved));
        uow.commit(changes).await
    });
    wait_for_a_lock(&pool).await;
    sqlx::query(CLOSE)
        .bind(Uuid::now_v7())
        .bind(pg.company_id)
        .bind(pg.account.id())
        .bind(date("2026-10-01"))
        .execute(&mut *holder)
        .await
        .unwrap();
    holder.commit().await.unwrap();

    let refused = write.await.unwrap().unwrap_err();

    assert_eq!(closed(refused).month, date("2026-10-01"));
    let on: NaiveDate =
        sqlx::query_scalar("SELECT occurred_on FROM finance.transactions WHERE id = $1")
            .bind(stored.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(on, date("2026-10-10"));
}
