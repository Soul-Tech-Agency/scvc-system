use std::sync::Arc;
use std::time::Duration;

use shared_kernel::events::ActionPerformed;
use shared_kernel::period_lock::share_periods;
use shared_kernel::{Caller, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::*;
use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
use crate::application::ports::fakes::owner_count::FakeOwnerCount;
use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
use crate::application::repositories::traits::bank_statement_repository::{
    BankStatementRepository, NewExclusion, NewMatch, Pick, StatementWrite,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::bank_statement::reconciliation::ReconciliationReader;
use crate::application::usecases::fixtures::{date, owner};
use crate::application::usecases::period_close::close::{
    CloseAccountPeriodRequest, CloseAccountPeriodUseCase,
};
use crate::enterprise::entities::account::{Account, BankDetails};
use crate::enterprise::entities::bank_statement::{BankStatement, StatementUpload};
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::statement::close_check::ComparedSource;
use crate::enterprise::statement::ofx::parse;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::reopen_reason::ReopenReason;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;
use crate::infra::database::bank_statement_repository::PgBankStatementRepository;
use crate::infra::database::testing::migrate;
use crate::infra::database::unit_of_work::PgUnitOfWork;

const SAMPLE: &[u8] =
    include_bytes!("../../../../tests/fixtures/ofx/sicredi-2026-07-single-fee.ofx");
const JULY: &str = "2026-07-01";
const AUGUST: &str = "2026-08-01";
const CLOSE: &str = "INSERT INTO finance.account_period_closes
   (id, company_id, account_id, month, closed_by, closed_at, system_balance, compared_balance,
    compared_source, matched_lines)
 VALUES ($1, $2, $3, $4, gen_random_uuid(), now(), 0, 0, 'counted', 0)";
const MONTH_CLOSE: &str = "INSERT INTO finance.month_closes
   (id, company_id, month, closed_by, closed_at, close_cause)
 VALUES ($1, $2, $3, gen_random_uuid(), now(), 'last_account')";

fn action(id: Uuid) -> ActionPerformed {
    ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "account_period_close",
        id,
    )
}

fn intent() -> MonthCloseIntent {
    let id = Uuid::now_v7();
    MonthCloseIntent {
        id,
        action: ActionPerformed::new(
            &Caller::system(None),
            "finance.month_period.close",
            "month_close",
            id,
        ),
        events: Vec::new(),
    }
}

fn reason() -> ReopenReason {
    ReopenReason::parse("Nota de julho chegou atrasada.").unwrap()
}

struct Pg {
    pool: PgPool,
    repository: PgPeriodCloseRepository,
    uow: PgUnitOfWork,
    company_id: Uuid,
    account: Account,
    category: Category,
}

impl Pg {
    async fn new(pool: &PgPool, kind: AccountKind, opening_balance: i64) -> Self {
        migrate(pool).await;
        let company_id = Uuid::now_v7();
        let bank = (kind == AccountKind::Bank)
            .then(|| BankDetails::new("748", "0101", "23456-7").unwrap());
        let account = Account::new(
            company_id,
            "Sicredi",
            kind,
            bank,
            opening_balance,
            date("2026-01-01"),
        )
        .unwrap();
        let category = Category::new(company_id, "Tarifas", CategoryKind::Expense).unwrap();
        let uow = PgUnitOfWork::new(pool.clone());
        let mut changes = Changes::audited(action(account.id()));
        changes.accounts.push(Stored::New(account.clone()));
        changes.categories.push(Stored::New(category.clone()));
        assert!(uow.commit(changes).await.unwrap());
        Self {
            pool: pool.clone(),
            repository: PgPeriodCloseRepository::new(pool.clone()),
            uow,
            company_id,
            account,
            category,
        }
    }

    async fn cash(pool: &PgPool) -> Self {
        Self::new(pool, AccountKind::Cash, 10_000).await
    }

    fn transaction(&self, occurred_on: &str, amount: i64) -> Transaction {
        Transaction::new(TransactionDraft {
            company_id: self.company_id,
            account_id: self.account.id(),
            direction: CashDirection::Out,
            amount,
            occurred_on: date(occurred_on),
            description: "Tarifa",
            origin: TransactionOrigin::Manual(self.category.id()),
        })
        .unwrap()
    }

    async fn write(&self, occurred_on: &str, amount: i64) -> Uuid {
        let transaction = self.transaction(occurred_on, amount);
        let id = transaction.id();
        let mut changes = Changes::audited(action(id));
        changes.transactions.push(Stored::New(transaction));
        assert!(self.uow.commit(changes).await.unwrap());
        id
    }

    async fn first_month(&self, month: &str) {
        let written = self
            .repository
            .save_close_settings(
                &CloseSettingsChange {
                    company_id: self.company_id,
                    account_id: self.account.id(),
                    statement_mode: StatementMode::of(self.account.kind(), None),
                    first_close_month: Some(date(month)),
                    version: 0,
                    leaves_statement: false,
                    updated_by: Uuid::now_v7(),
                    updated_at: shared_kernel::now(),
                },
                &action(self.account.id()),
            )
            .await
            .unwrap();
        assert_eq!(written, SettingsWrite::Saved);
    }

    async fn snapshot(&self, month: &str) -> CloseSnapshot {
        let mut conn = self.pool.acquire().await.unwrap();
        current_snapshot(
            &mut conn,
            self.company_id,
            self.account.id(),
            self.account.kind().as_str(),
            date(month),
        )
        .await
        .unwrap()
    }

    fn new_close(&self, month: &str, balance: i64) -> NewAccountClose {
        NewAccountClose {
            id: Uuid::now_v7(),
            company_id: self.company_id,
            account_id: self.account.id(),
            month: date(month),
            closed_by: Uuid::now_v7(),
            closed_at: shared_kernel::now(),
            system_balance: balance,
            compared_balance: balance,
            compared_source: ComparedSource::Counted,
            statement_id: None,
            statement_sha256: None,
            matched_lines: 0,
        }
    }

    async fn close(&self, month: &str, balance: i64) -> Result<CloseWrite, RepositoryError> {
        let expected = self.snapshot(month).await;
        let close = self.new_close(month, balance);
        self.repository
            .close_period(&close, &expected, &intent(), &action(close.id), &[])
            .await
    }

    async fn raw_close(&self, month: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(CLOSE)
            .bind(id)
            .bind(self.company_id)
            .bind(self.account.id())
            .bind(date(month))
            .execute(&self.pool)
            .await
            .unwrap();
        id
    }

    async fn raw_month_close(&self, month: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(MONTH_CLOSE)
            .bind(id)
            .bind(self.company_id)
            .bind(date(month))
            .execute(&self.pool)
            .await
            .unwrap();
        id
    }

    fn reopen(&self, month: &str) -> AccountReopen {
        AccountReopen {
            company_id: self.company_id,
            account_id: self.account.id(),
            month: date(month),
            reopened_by: Uuid::now_v7(),
            reopened_at: shared_kernel::now(),
            reason: reason(),
        }
    }

    async fn live_closes(&self) -> Vec<NaiveDate> {
        sqlx::query_scalar(
            "SELECT month FROM finance.account_period_closes
             WHERE company_id = $1 AND account_id = $2 AND reopened_at IS NULL
             ORDER BY month",
        )
        .bind(self.company_id)
        .bind(self.account.id())
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn events(&self, event_type: &str) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM outbox.events WHERE event_type = $1")
            .bind(event_type)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

async fn bounded<T>(task: tokio::task::JoinHandle<T>) -> T {
    tokio::time::timeout(Duration::from_secs(30), task)
        .await
        .expect("the racing side did not finish within 30 s")
        .unwrap()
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

fn is_conflict(result: &Result<impl std::fmt::Debug, RepositoryError>) -> bool {
    matches!(result, Err(RepositoryError::Conflict(_)))
}

#[sqlx::test(migrations = false)]
async fn a_close_is_written_with_its_figures_its_audit_and_its_event(pool: PgPool) {
    let pg = Pg::cash(&pool).await;
    pg.write("2026-07-10", 1_000).await;
    let expected = pg.snapshot(JULY).await;
    let close = pg.new_close(JULY, 9_000);
    let audit = ActionPerformed::new(
        &Caller::system(None),
        "finance.account_period.close",
        "account_period_close",
        close.id,
    );
    let written = pg
        .repository
        .close_period(&close, &expected, &intent(), &audit, &[])
        .await
        .unwrap();

    assert_eq!(written, CloseWrite::ClosedWithMonth);
    let row: (i64, i64, String, Option<Uuid>, i32) = sqlx::query_as(
        "SELECT system_balance, compared_balance, compared_source, statement_id, matched_lines
         FROM finance.account_period_closes WHERE account_id = $1",
    )
    .bind(pg.account.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row, (9_000, 9_000, "counted".to_string(), None, 0));
    let audits: Vec<String> = sqlx::query_scalar(
        "SELECT payload->'payload'->>'entity_id' FROM outbox.events
         WHERE event_type = 'ActionPerformed'
           AND payload->'payload'->>'action' = 'finance.account_period.close'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audits, [close.id.to_string()]);
}

#[sqlx::test(migrations = false)]
async fn a_second_close_of_the_same_month_answers_already_closed_and_writes_nothing(pool: PgPool) {
    let pg = Pg::cash(&pool).await;
    assert_eq!(
        pg.close(JULY, 10_000).await.unwrap(),
        CloseWrite::ClosedWithMonth
    );
    let expected = pg.snapshot(JULY).await;
    let again = pg.new_close(JULY, 10_000);

    let written = pg
        .repository
        .close_period(&again, &expected, &intent(), &action(again.id), &[])
        .await
        .unwrap();

    assert_eq!(written, CloseWrite::AlreadyClosed);
    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.account_period_closes WHERE account_id = $1",
    )
    .bind(pg.account.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 1);
}

#[sqlx::test(migrations = false)]
async fn a_close_whose_checked_data_changed_answers_conflict_and_writes_nothing(pool: PgPool) {
    let pg = Pg::cash(&pool).await;
    let expected = pg.snapshot(JULY).await;
    pg.write("2026-07-20", 500).await;
    let close = pg.new_close(JULY, 10_000);

    let written = pg
        .repository
        .close_period(&close, &expected, &intent(), &action(close.id), &[])
        .await;

    assert!(is_conflict(&written), "{written:?}");
    assert!(pg.live_closes().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_close_whose_settings_or_previous_month_changed_answers_conflict(pool: PgPool) {
    let pg = Pg::cash(&pool).await;
    let expected = pg.snapshot(AUGUST).await;
    pg.first_month(JULY).await;
    let close = pg.new_close(AUGUST, 10_000);
    let written = pg
        .repository
        .close_period(&close, &expected, &intent(), &action(close.id), &[])
        .await;
    assert!(is_conflict(&written), "{written:?}");

    let expected = pg.snapshot(AUGUST).await;
    pg.raw_close(JULY).await;
    let written = pg
        .repository
        .close_period(&close, &expected, &intent(), &action(close.id), &[])
        .await;
    assert!(is_conflict(&written), "{written:?}");
    assert_eq!(pg.live_closes().await, [date(JULY)]);
}

#[sqlx::test(migrations = false)]
async fn a_close_waits_for_a_writer_holding_the_key_and_then_answers_conflict(pool: PgPool) {
    let pg = Pg::cash(&pool).await;
    let expected = pg.snapshot(JULY).await;
    let mut writer = pool.begin().await.unwrap();
    share_periods(&mut writer, &[(pg.company_id, date(JULY))])
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO finance.transactions
           (id, company_id, account_id, direction, amount, occurred_on, description, origin,
            origin_id, category_id, created_at)
         VALUES (gen_random_uuid(), $1, $2, 'out', 700, '2026-07-15', 'Tarifa', 'manual', NULL,
                 $3, now())",
    )
    .bind(pg.company_id)
    .bind(pg.account.id())
    .bind(pg.category.id())
    .execute(&mut *writer)
    .await
    .unwrap();
    let close = pg.new_close(JULY, 10_000);
    let repository = PgPeriodCloseRepository::new(pool.clone());
    let closing = tokio::spawn(async move {
        repository
            .close_period(&close, &expected, &intent(), &action(close.id), &[])
            .await
    });
    wait_for_a_lock(&pool).await;
    writer.commit().await.unwrap();

    let written = bounded(closing).await;

    assert!(is_conflict(&written), "{written:?}");
    assert!(pg.live_closes().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_close_waits_for_an_earlier_month_writer_holding_the_account_and_then_answers_conflict(
    pool: PgPool,
) {
    let pg = Pg::cash(&pool).await;
    let expected = pg.snapshot(JULY).await;
    let mut writer = pool.begin().await.unwrap();
    share_periods(&mut writer, &[(pg.company_id, date("2026-06-01"))])
        .await
        .unwrap();
    sqlx::query("SELECT id FROM finance.accounts WHERE id = $1 FOR SHARE")
        .bind(pg.account.id())
        .execute(&mut *writer)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO finance.transactions
           (id, company_id, account_id, direction, amount, occurred_on, description, origin,
            origin_id, category_id, created_at)
         VALUES (gen_random_uuid(), $1, $2, 'out', 700, '2026-06-15', 'Tarifa', 'manual', NULL,
                 $3, now())",
    )
    .bind(pg.company_id)
    .bind(pg.account.id())
    .bind(pg.category.id())
    .execute(&mut *writer)
    .await
    .unwrap();
    let close = pg.new_close(JULY, 10_000);
    let repository = PgPeriodCloseRepository::new(pool.clone());
    let closing = tokio::spawn(async move {
        repository
            .close_period(&close, &expected, &intent(), &action(close.id), &[])
            .await
    });
    wait_for_a_lock(&pool).await;
    writer.commit().await.unwrap();

    let written = bounded(closing).await;

    assert!(is_conflict(&written), "{written:?}");
    assert!(pg.live_closes().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_reopen_marks_the_month_every_later_close_and_the_month_closes_with_the_reason(
    pool: PgPool,
) {
    let pg = Pg::cash(&pool).await;
    let june = pg.raw_close("2026-06-01").await;
    let july = pg.raw_close(JULY).await;
    let august = pg.raw_close(AUGUST).await;
    let month_close = pg.raw_month_close(JULY).await;
    pg.raw_month_close("2026-06-01").await;
    let expected = pg
        .repository
        .reopen_set(pg.company_id, pg.account.id(), date(JULY))
        .await
        .unwrap();
    assert_eq!(expected.account_months(), [date(JULY), date(AUGUST)]);
    assert_eq!(expected.company_months(), [date(JULY)]);

    let written = pg
        .repository
        .reopen_period(&pg.reopen(JULY), &expected, &action(july), &[])
        .await
        .unwrap();

    assert_eq!(written, ReopenWrite::Reopened);
    assert_eq!(pg.live_closes().await, [date("2026-06-01")]);
    let causes: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, reopen_cause, reopen_reason FROM finance.account_period_closes
         WHERE account_id = $1 AND reopened_at IS NOT NULL ORDER BY month",
    )
    .bind(pg.account.id())
    .fetch_all(&pool)
    .await
    .unwrap();
    let text = reason().as_str().to_string();
    assert_eq!(
        causes,
        [
            (july, "account".to_string(), text.clone()),
            (august, "earlier_account".to_string(), text.clone()),
        ]
    );
    let months: Vec<(Uuid, Option<String>)> = sqlx::query_as(
        "SELECT id, reopen_cause FROM finance.month_closes WHERE company_id = $1 ORDER BY month",
    )
    .bind(pg.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(months[1], (month_close, Some("account_reopen".to_string())));
    assert_eq!(months[0].1, None);
    assert_ne!(june, july);
}

#[sqlx::test(migrations = false)]
async fn a_reopen_of_a_month_without_a_live_close_answers_not_closed(pool: PgPool) {
    let pg = Pg::cash(&pool).await;
    let july = pg.raw_close(JULY).await;
    let expected = pg
        .repository
        .reopen_set(pg.company_id, pg.account.id(), date(JULY))
        .await
        .unwrap();
    assert_eq!(
        pg.repository
            .reopen_period(&pg.reopen(JULY), &expected, &action(july), &[])
            .await
            .unwrap(),
        ReopenWrite::Reopened
    );

    let again = pg
        .repository
        .reopen_period(&pg.reopen(JULY), &expected, &action(july), &[])
        .await
        .unwrap();

    assert_eq!(again, ReopenWrite::NotClosed);
}

#[sqlx::test(migrations = false)]
async fn a_reopen_whose_set_changed_since_the_read_answers_conflict_and_writes_nothing(
    pool: PgPool,
) {
    let pg = Pg::cash(&pool).await;
    let july = pg.raw_close(JULY).await;
    let expected = pg
        .repository
        .reopen_set(pg.company_id, pg.account.id(), date(JULY))
        .await
        .unwrap();
    pg.raw_close(AUGUST).await;

    let written = pg
        .repository
        .reopen_period(&pg.reopen(JULY), &expected, &action(july), &[])
        .await;

    assert!(is_conflict(&written), "{written:?}");
    assert_eq!(pg.live_closes().await, [date(JULY), date(AUGUST)]);
}

#[sqlx::test(migrations = false)]
async fn a_reopen_waits_for_a_close_holding_the_account_and_then_answers_conflict(pool: PgPool) {
    let pg = Pg::cash(&pool).await;
    let july = pg.raw_close(JULY).await;
    let expected = pg
        .repository
        .reopen_set(pg.company_id, pg.account.id(), date(JULY))
        .await
        .unwrap();
    let mut closer = pool.begin().await.unwrap();
    hold_periods(&mut closer, &[(pg.company_id, date(AUGUST))])
        .await
        .unwrap();
    sqlx::query("SELECT id FROM finance.accounts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(pg.account.id())
        .execute(&mut *closer)
        .await
        .unwrap();
    sqlx::query(CLOSE)
        .bind(Uuid::now_v7())
        .bind(pg.company_id)
        .bind(pg.account.id())
        .bind(date(AUGUST))
        .execute(&mut *closer)
        .await
        .unwrap();
    let reopen = pg.reopen(JULY);
    let repository = PgPeriodCloseRepository::new(pool.clone());
    let reopening = tokio::spawn(async move {
        repository
            .reopen_period(&reopen, &expected, &action(july), &[])
            .await
    });
    wait_for_a_lock(&pool).await;
    closer.commit().await.unwrap();

    let written = bounded(reopening).await;

    assert!(is_conflict(&written), "{written:?}");
    assert_eq!(pg.live_closes().await, [date(JULY), date(AUGUST)]);
}

#[sqlx::test(migrations = false)]
async fn a_close_waits_for_a_reopen_holding_the_account_and_then_answers_conflict(pool: PgPool) {
    let pg = Pg::cash(&pool).await;
    pg.raw_close(JULY).await;
    let expected = pg.snapshot(AUGUST).await;
    assert!(expected.previous_closed);
    let mut reopener = pool.begin().await.unwrap();
    hold_periods(&mut reopener, &[(pg.company_id, date(JULY))])
        .await
        .unwrap();
    sqlx::query("SELECT id FROM finance.accounts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(pg.account.id())
        .execute(&mut *reopener)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE finance.account_period_closes
         SET reopened_by = gen_random_uuid(), reopened_at = now(),
             reopen_reason = 'Nota de julho chegou atrasada.', reopen_cause = 'account'
         WHERE account_id = $1",
    )
    .bind(pg.account.id())
    .execute(&mut *reopener)
    .await
    .unwrap();
    let close = pg.new_close(AUGUST, 10_000);
    let repository = PgPeriodCloseRepository::new(pool.clone());
    let closing = tokio::spawn(async move {
        repository
            .close_period(&close, &expected, &intent(), &action(close.id), &[])
            .await
    });
    wait_for_a_lock(&pool).await;
    reopener.commit().await.unwrap();

    let written = bounded(closing).await;

    assert!(is_conflict(&written), "{written:?}");
    assert!(pg.live_closes().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_reopen_holds_only_the_keys_of_the_closed_months(pool: PgPool) {
    let pg = Pg::cash(&pool).await;
    let july = pg.raw_close(JULY).await;
    pg.raw_close(AUGUST).await;
    let expected = pg
        .repository
        .reopen_set(pg.company_id, pg.account.id(), date(JULY))
        .await
        .unwrap();
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.accounts WHERE id = $1 FOR SHARE")
        .bind(pg.account.id())
        .execute(&mut *blocker)
        .await
        .unwrap();
    let reopen = pg.reopen(JULY);
    let repository = PgPeriodCloseRepository::new(pool.clone());
    let reopening = tokio::spawn(async move {
        repository
            .reopen_period(&reopen, &expected, &action(july), &[])
            .await
    });
    wait_for_a_lock(&pool).await;
    let advisory: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_locks
         WHERE locktype = 'advisory' AND granted
           AND database = (SELECT oid FROM pg_database WHERE datname = current_database())",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    blocker.commit().await.unwrap();

    assert_eq!(advisory, 2);
    assert_eq!(bounded(reopening).await.unwrap(), ReopenWrite::Reopened);
}

#[sqlx::test(migrations = false)]
async fn the_settings_are_versioned_and_locked_by_a_live_close(pool: PgPool) {
    let pg = Pg::cash(&pool).await;
    pg.first_month(JULY).await;
    let settings = pg
        .repository
        .close_settings(pg.company_id, pg.account.id())
        .await
        .unwrap();
    assert_eq!(
        settings,
        CloseSettings {
            statement_mode: Some(StatementMode::WithoutStatement),
            first_close_month: Some(date(JULY)),
            version: 1,
            last_closed_month: None,
        }
    );
    let change = CloseSettingsChange {
        company_id: pg.company_id,
        account_id: pg.account.id(),
        statement_mode: StatementMode::WithoutStatement,
        first_close_month: Some(date(AUGUST)),
        version: 0,
        leaves_statement: false,
        updated_by: Uuid::now_v7(),
        updated_at: shared_kernel::now(),
    };
    let stale = pg
        .repository
        .save_close_settings(&change, &action(pg.account.id()))
        .await;
    assert!(is_conflict(&stale), "{stale:?}");

    pg.raw_close(JULY).await;
    let locked = pg
        .repository
        .save_close_settings(
            &CloseSettingsChange {
                version: 1,
                ..change
            },
            &action(pg.account.id()),
        )
        .await
        .unwrap();
    assert_eq!(locked, SettingsWrite::Closed);
    let after = pg
        .repository
        .close_settings(pg.company_id, pg.account.id())
        .await
        .unwrap();
    assert_eq!(
        (
            after.first_close_month,
            after.version,
            after.last_closed_month
        ),
        (Some(date(JULY)), 1, Some(date(JULY)))
    );
}

async fn store_statement(pg: &Pg) -> BankStatement {
    let text = String::from_utf8(SAMPLE.to_vec()).unwrap().replacen(
        "0000000000000000",
        "0000000101234567",
        1,
    );
    let bytes = text.into_bytes();
    let statement = BankStatement::read(
        StatementUpload {
            company_id: pg.company_id,
            account_id: pg.account.id(),
            month: date(JULY),
            sha256: [7; 32],
            size_bytes: bytes.len(),
            uploaded_by: Uuid::now_v7(),
            uploaded_at: shared_kernel::now(),
        },
        parse(&bytes).unwrap(),
    )
    .unwrap();
    PgBankStatementRepository::new(pg.pool.clone())
        .create(&statement, &bytes, &action(statement.id()))
        .await
        .unwrap();
    statement
}

#[sqlx::test(migrations = false)]
async fn leaving_the_statement_is_refused_while_a_statement_exists(pool: PgPool) {
    let pg = Pg::new(&pool, AccountKind::Bank, 0).await;
    store_statement(&pg).await;

    let written = pg
        .repository
        .save_close_settings(
            &CloseSettingsChange {
                company_id: pg.company_id,
                account_id: pg.account.id(),
                statement_mode: StatementMode::WithoutStatement,
                first_close_month: None,
                version: 0,
                leaves_statement: true,
                updated_by: Uuid::now_v7(),
                updated_at: shared_kernel::now(),
            },
            &action(pg.account.id()),
        )
        .await
        .unwrap();

    assert_eq!(written, SettingsWrite::Statement(date(JULY)));
}

#[sqlx::test(migrations = false)]
async fn the_usecase_closes_a_reconciled_bank_month_with_the_statement(pool: PgPool) {
    let pg = Pg::new(&pool, AccountKind::Bank, 44_700).await;
    pg.first_month(JULY).await;
    let statement = store_statement(&pg).await;
    let transaction = pg.write("2026-07-27", 5_200).await;
    let statements = Arc::new(PgBankStatementRepository::new(pool.clone()));
    let line = Pick {
        id: statement.lines()[0].id,
        amount: -5_200,
    };
    let picked = Pick {
        id: transaction,
        amount: -5_200,
    };
    let at = shared_kernel::now();
    statements
        .create_match(
            &statement,
            &NewMatch {
                id: Uuid::now_v7(),
                created_by: Uuid::now_v7(),
                created_at: at,
                lines: vec![line],
                transactions: vec![picked],
            },
            &action(statement.id()),
        )
        .await
        .unwrap();
    statements
        .exclude(
            &statement,
            &NewExclusion {
                line,
                transaction: picked,
                created_by: Uuid::now_v7(),
                created_at: at,
            },
            &action(statement.id()),
        )
        .await
        .unwrap();
    let reader = Arc::new(ReconciliationReader::new(
        statements,
        Arc::new(FakePartnerDirectory::default()),
        Arc::new(FakeMemberDirectory::default()),
        Arc::new(FakeOwnerCount::default()),
    ));
    let usecase = CloseAccountPeriodUseCase::new(
        reader,
        Arc::new(PgPeriodCloseRepository::new(pool.clone())),
        Arc::new(
            crate::infra::database::month_close_repository::PgMonthCloseRepository::new(
                pool.clone(),
            ),
        ),
    );

    let closed = usecase
        .handle(
            &owner(pg.company_id),
            CloseAccountPeriodRequest {
                account_id: pg.account.id(),
                month: date(JULY),
                counted_balance_cents: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(closed.data.record.compared_source, "ledger");
    assert_eq!(closed.data.record.system_balance, 39_500);
    let row: (Option<Uuid>, Option<Vec<u8>>, i32) = sqlx::query_as(
        "SELECT statement_id, statement_sha256, matched_lines
         FROM finance.account_period_closes WHERE account_id = $1",
    )
    .bind(pg.account.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row, (Some(statement.id()), Some(vec![7; 32]), 1));
    assert_eq!(pg.events("AccountPeriodClosed").await, 1);
}

async fn hold_settings_change(
    pool: &PgPool,
    pg: &Pg,
    mode: StatementMode,
    first: &str,
    version: i64,
) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let mut settings = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.accounts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(pg.account.id())
        .execute(&mut *settings)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO finance.account_close_settings
           (account_id, company_id, statement_mode, first_close_month, version, updated_by,
            updated_at)
         VALUES ($1, $2, $3, $4, $5, gen_random_uuid(), now())
         ON CONFLICT (account_id) DO UPDATE
           SET statement_mode = EXCLUDED.statement_mode,
               first_close_month = EXCLUDED.first_close_month, version = EXCLUDED.version",
    )
    .bind(pg.account.id())
    .bind(pg.company_id)
    .bind(mode.as_str())
    .bind(date(first))
    .bind(version)
    .execute(&mut *settings)
    .await
    .unwrap();
    settings
}

#[sqlx::test(migrations = false)]
async fn a_close_waits_for_a_settings_change_holding_the_account_and_then_answers_conflict(
    pool: PgPool,
) {
    let pg = Pg::cash(&pool).await;
    pg.first_month(JULY).await;
    let expected = pg.snapshot(JULY).await;
    let settings =
        hold_settings_change(&pool, &pg, StatementMode::WithoutStatement, AUGUST, 2).await;
    let close = pg.new_close(JULY, 10_000);
    let repository = PgPeriodCloseRepository::new(pool.clone());
    let closing = tokio::spawn(async move {
        repository
            .close_period(&close, &expected, &intent(), &action(close.id), &[])
            .await
    });
    wait_for_a_lock(&pool).await;
    settings.commit().await.unwrap();

    let written = bounded(closing).await;

    assert!(is_conflict(&written), "{written:?}");
    assert!(pg.live_closes().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn an_upload_waits_for_a_switch_to_without_statement_and_then_is_refused(pool: PgPool) {
    let pg = Pg::new(&pool, AccountKind::Bank, 0).await;
    let settings = hold_settings_change(&pool, &pg, StatementMode::WithoutStatement, JULY, 1).await;
    let statements = PgBankStatementRepository::new(pool.clone());
    let text = String::from_utf8(SAMPLE.to_vec()).unwrap().replacen(
        "0000000000000000",
        "0000000101234567",
        1,
    );
    let bytes = text.into_bytes();
    let statement = BankStatement::read(
        StatementUpload {
            company_id: pg.company_id,
            account_id: pg.account.id(),
            month: date(JULY),
            sha256: [7; 32],
            size_bytes: bytes.len(),
            uploaded_by: Uuid::now_v7(),
            uploaded_at: shared_kernel::now(),
        },
        parse(&bytes).unwrap(),
    )
    .unwrap();
    let uploading = tokio::spawn(async move {
        statements
            .create(&statement, &bytes, &action(statement.id()))
            .await
    });
    wait_for_a_lock(&pool).await;
    settings.commit().await.unwrap();

    let written = bounded(uploading).await.unwrap();

    assert_eq!(written, StatementWrite::NotExpected);
    let stored: i64 =
        sqlx::query_scalar("SELECT count(*) FROM finance.bank_statements WHERE company_id = $1")
            .bind(pg.company_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, 0);
}

#[sqlx::test(migrations = false)]
async fn a_held_account_row_answers_conflict_within_the_lock_timeout(pool: PgPool) {
    let pg = Pg::cash(&pool).await;
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.accounts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(pg.account.id())
        .execute(&mut *holder)
        .await
        .unwrap();
    let started = std::time::Instant::now();

    let written = pg
        .repository
        .save_close_settings(
            &CloseSettingsChange {
                company_id: pg.company_id,
                account_id: pg.account.id(),
                statement_mode: StatementMode::WithoutStatement,
                first_close_month: Some(date(JULY)),
                version: 0,
                leaves_statement: false,
                updated_by: Uuid::now_v7(),
                updated_at: shared_kernel::now(),
            },
            &action(pg.account.id()),
        )
        .await;

    let waited = started.elapsed();
    holder.rollback().await.unwrap();
    assert!(is_conflict(&written), "{written:?}");
    assert!(
        waited >= Duration::from_secs(9) && waited < Duration::from_secs(20),
        "{waited:?}"
    );
}

async fn hold_account_row(
    pool: &PgPool,
    account_id: Uuid,
) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.accounts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(account_id)
        .execute(&mut *holder)
        .await
        .unwrap();
    holder
}

fn within_the_lock_timeout(waited: Duration) {
    assert!(
        waited >= Duration::from_secs(9) && waited < Duration::from_secs(20),
        "{waited:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn a_close_waiting_on_a_held_account_row_answers_conflict_within_the_lock_timeout(
    pool: PgPool,
) {
    let pg = Pg::cash(&pool).await;
    let expected = pg.snapshot(JULY).await;
    let holder = hold_account_row(&pool, pg.account.id()).await;
    let started = std::time::Instant::now();

    let close = pg.new_close(JULY, 0);
    let written = pg
        .repository
        .close_period(&close, &expected, &intent(), &action(close.id), &[])
        .await;

    let waited = started.elapsed();
    holder.rollback().await.unwrap();
    assert!(is_conflict(&written), "{written:?}");
    within_the_lock_timeout(waited);
    assert!(pg.live_closes().await.is_empty());
    assert_eq!(pg.events("AccountPeriodClosed").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_reopen_waiting_on_a_held_account_row_answers_conflict_within_the_lock_timeout(
    pool: PgPool,
) {
    let pg = Pg::cash(&pool).await;
    let july = pg.raw_close(JULY).await;
    let expected = pg
        .repository
        .reopen_set(pg.company_id, pg.account.id(), date(JULY))
        .await
        .unwrap();
    let holder = hold_account_row(&pool, pg.account.id()).await;
    let started = std::time::Instant::now();

    let written = pg
        .repository
        .reopen_period(&pg.reopen(JULY), &expected, &action(july), &[])
        .await;

    let waited = started.elapsed();
    holder.rollback().await.unwrap();
    assert!(is_conflict(&written), "{written:?}");
    within_the_lock_timeout(waited);
    assert_eq!(pg.live_closes().await, [date(JULY)]);
}

#[test]
fn only_the_company_purge_deletes_a_close() {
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
            let squashed = code.split_whitespace().collect::<Vec<_>>().join(" ");
            for needle in [
                "DELETE FROM finance.account_period_closes",
                "DELETE FROM finance.month_closes",
                "TRUNCATE",
            ] {
                if squashed.contains(needle) {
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
    hits.sort();
    assert_eq!(
        hits,
        [
            "company_data_repository.rs: DELETE FROM finance.account_period_closes",
            "company_data_repository.rs: DELETE FROM finance.month_closes",
        ]
    );
}
