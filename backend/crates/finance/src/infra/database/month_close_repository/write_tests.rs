use std::time::Duration;

use shared_kernel::Caller;
use shared_kernel::events::ActionPerformed;
use shared_kernel::period_lock::period_key;
use sqlx::{Acquire, PgPool};

use super::*;
use crate::application::repositories::traits::period_close_repository::{
    AccountReopen, CloseSettingsChange, CloseWrite, MonthCloseIntent, NewAccountClose,
    PeriodCloseRepository, SettingsWrite,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::fixtures::date;
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::statement::close_check::ComparedSource;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::reopen_reason::ReopenReason;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;
use crate::infra::database::period_close_repository::{PgPeriodCloseRepository, current_snapshot};
use crate::infra::database::testing::migrate;
use crate::infra::database::unit_of_work::{PgUnitOfWork, company_key};

const JULY: &str = "2026-07-01";
const AUGUST: &str = "2026-08-01";
const REASON: &str = "Nota de julho chegou atrasada.";

fn action(name: &str, id: Uuid) -> ActionPerformed {
    ActionPerformed::new(&Caller::system(None), name, "month_close", id)
}

struct Company {
    pool: PgPool,
    company_id: Uuid,
    closes: PgPeriodCloseRepository,
    months: PgMonthCloseRepository,
}

impl Company {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        Self {
            pool: pool.clone(),
            company_id: Uuid::now_v7(),
            closes: PgPeriodCloseRepository::new(pool.clone()),
            months: PgMonthCloseRepository::new(pool.clone()),
        }
    }

    async fn account(&self, name: &str, first_month: Option<&str>) -> Account {
        let account = Account::new(
            self.company_id,
            name,
            AccountKind::Cash,
            None,
            0,
            date("2026-01-01"),
        )
        .unwrap();
        let mut changes = Changes::audited(action("finance.test", account.id()));
        changes.accounts.push(Stored::New(account.clone()));
        assert!(
            PgUnitOfWork::new(self.pool.clone())
                .commit(changes)
                .await
                .unwrap()
        );
        if let Some(month) = first_month {
            sqlx::query(
                "INSERT INTO finance.account_close_settings
                   (account_id, company_id, statement_mode, first_close_month, version,
                    updated_by, updated_at)
                 VALUES ($1, $2, 'without_statement', $3, 1, gen_random_uuid(), now())",
            )
            .bind(account.id())
            .bind(self.company_id)
            .bind(date(month))
            .execute(&self.pool)
            .await
            .unwrap();
        }
        account
    }

    async fn raw_close(&self, account: &Account, month: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.account_period_closes
               (id, company_id, account_id, month, closed_by, closed_at, system_balance,
                compared_balance, compared_source, matched_lines)
             VALUES ($1, $2, $3, $4, gen_random_uuid(), now(), 0, 0, 'counted', 0)",
        )
        .bind(id)
        .bind(self.company_id)
        .bind(account.id())
        .bind(date(month))
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    async fn close(&self, account: &Account, month: &str) -> Result<CloseWrite, RepositoryError> {
        let expected = {
            let mut conn = self.pool.acquire().await.unwrap();
            current_snapshot(
                &mut conn,
                self.company_id,
                account.id(),
                "cash",
                date(month),
            )
            .await
            .unwrap()
        };
        let close = NewAccountClose {
            id: Uuid::now_v7(),
            company_id: self.company_id,
            account_id: account.id(),
            month: date(month),
            closed_by: Uuid::now_v7(),
            closed_at: shared_kernel::now(),
            system_balance: expected.system_balance,
            compared_balance: expected.system_balance,
            compared_source: ComparedSource::Counted,
            statement_id: None,
            statement_sha256: None,
            matched_lines: 0,
        };
        let month_id = Uuid::now_v7();
        let intent = MonthCloseIntent {
            id: month_id,
            action: action("finance.month_period.close", month_id),
            events: Vec::new(),
        };
        self.closes
            .close_period(
                &close,
                &expected,
                &intent,
                &action("finance.account_period.close", close.id),
                &[],
            )
            .await
    }

    fn new_month_close(&self, month: &str) -> NewMonthClose {
        NewMonthClose {
            id: Uuid::now_v7(),
            company_id: self.company_id,
            month: date(month),
            closed_by: Uuid::now_v7(),
            closed_at: shared_kernel::now(),
        }
    }

    async fn close_month(&self, month: &str) -> Result<MonthCloseWrite, RepositoryError> {
        let close = self.new_month_close(month);
        self.months
            .close_month(&close, &action("finance.month_period.close", close.id), &[])
            .await
    }

    async fn live_month(&self, month: &str) -> Option<(Uuid, String, DateTime<Utc>)> {
        sqlx::query_as(
            "SELECT id, close_cause, closed_at FROM finance.month_closes
             WHERE company_id = $1 AND month = $2 AND reopened_at IS NULL",
        )
        .bind(self.company_id)
        .bind(date(month))
        .fetch_optional(&self.pool)
        .await
        .unwrap()
    }

    async fn audits(&self, name: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events
             WHERE event_type = 'ActionPerformed' AND payload->'payload'->>'action' = $1",
        )
        .bind(name)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    fn reopen(&self, id: Uuid, month: &str) -> MonthReopen {
        MonthReopen {
            id,
            company_id: self.company_id,
            month: date(month),
            reopened_by: Uuid::now_v7(),
            reopened_at: shared_kernel::now(),
            reason: ReopenReason::parse(REASON).unwrap(),
        }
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

async fn key_is_free(pool: &PgPool, key: &str) -> bool {
    let mut conn = pool.acquire().await.unwrap();
    let got: bool =
        sqlx::query_scalar("SELECT pg_try_advisory_lock_shared(hashtextextended($1, 0))")
            .bind(key)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    sqlx::query("SELECT pg_advisory_unlock_all()")
        .execute(&mut *conn)
        .await
        .unwrap();
    got
}

#[sqlx::test(migrations = false)]
async fn the_last_account_close_closes_the_month_in_its_transaction(pool: PgPool) {
    let company = Company::new(&pool).await;
    let first = company.account("Caixa", Some(JULY)).await;
    let second = company.account("Caixa da balança", Some(JULY)).await;
    company.raw_close(&second, JULY).await;

    let written = company.close(&first, JULY).await.unwrap();

    assert_eq!(written, CloseWrite::ClosedWithMonth);
    let (_, cause, closed_at) = company.live_month(JULY).await.unwrap();
    assert_eq!(cause, "last_account");
    let account_closed_at: DateTime<Utc> = sqlx::query_scalar(
        "SELECT closed_at FROM finance.account_period_closes WHERE account_id = $1",
    )
    .bind(first.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(closed_at, account_closed_at);
    assert_eq!(company.audits("finance.month_period.close").await, 1);
}

#[sqlx::test(migrations = false)]
async fn an_open_required_account_or_a_missing_first_month_keeps_the_month_open(pool: PgPool) {
    let company = Company::new(&pool).await;
    let first = company.account("Caixa", Some(JULY)).await;
    company.account("Caixa sem configuração", None).await;
    company.account("Caixa novo", Some(AUGUST)).await;

    assert_eq!(
        company.close(&first, JULY).await.unwrap(),
        CloseWrite::Closed
    );
    assert!(company.live_month(JULY).await.is_none());
    assert_eq!(company.audits("finance.month_period.close").await, 0);
}

#[sqlx::test(migrations = false)]
async fn fechar_mes_closes_by_hand_names_open_accounts_and_refuses_a_repeat(pool: PgPool) {
    let company = Company::new(&pool).await;
    let first = company.account("Caixa", Some(JULY)).await;
    let second = company.account("Banco", Some(JULY)).await;
    company.raw_close(&first, JULY).await;

    let refused = company.close_month(JULY).await.unwrap();
    assert_eq!(
        refused,
        MonthCloseWrite::OpenAccounts(vec![(second.id(), "Banco".to_string())])
    );
    assert!(company.live_month(JULY).await.is_none());

    company.raw_close(&second, JULY).await;
    assert_eq!(
        company.close_month(JULY).await.unwrap(),
        MonthCloseWrite::Closed
    );
    assert_eq!(company.live_month(JULY).await.unwrap().1, "manual");
    assert_eq!(
        company.close_month(JULY).await.unwrap(),
        MonthCloseWrite::AlreadyClosed
    );
    assert_eq!(company.audits("finance.month_period.close").await, 1);
}

#[sqlx::test(migrations = false)]
async fn reabrir_mes_marks_only_the_month_and_refuses_a_stale_or_missing_close(pool: PgPool) {
    let company = Company::new(&pool).await;
    let first = company.account("Caixa", Some(JULY)).await;
    company.raw_close(&first, JULY).await;
    company.raw_close(&first, AUGUST).await;
    company.close_month(JULY).await.unwrap();
    company.close_month(AUGUST).await.unwrap();
    let (july, _, _) = company.live_month(JULY).await.unwrap();

    let stale = company
        .months
        .reopen_month(
            &company.reopen(Uuid::now_v7(), JULY),
            &action("finance.month_period.reopen", july),
            &[],
        )
        .await;
    assert!(matches!(stale, Err(RepositoryError::Conflict(_))));

    let written = company
        .months
        .reopen_month(
            &company.reopen(july, JULY),
            &action("finance.month_period.reopen", july),
            &[],
        )
        .await
        .unwrap();

    assert_eq!(written, MonthReopenWrite::Reopened);
    let row: (String, String) = sqlx::query_as(
        "SELECT reopen_cause, reopen_reason FROM finance.month_closes WHERE id = $1",
    )
    .bind(july)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row, ("month_reopen".to_string(), REASON.to_string()));
    assert!(company.live_month(AUGUST).await.is_some());
    let live_accounts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.account_period_closes
         WHERE account_id = $1 AND reopened_at IS NULL",
    )
    .bind(first.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(live_accounts, 2);
    let again = company
        .months
        .reopen_month(
            &company.reopen(july, JULY),
            &action("finance.month_period.reopen", july),
            &[],
        )
        .await
        .unwrap();
    assert_eq!(again, MonthReopenWrite::NotClosed);
    assert_eq!(company.audits("finance.month_period.reopen").await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_month_close_waits_for_a_new_account_holding_the_company_key_and_then_counts_it(
    pool: PgPool,
) {
    let company = Company::new(&pool).await;
    let first = company.account("Caixa", Some(JULY)).await;
    let mut writer = pool.acquire().await.unwrap();
    let mut writing = writer.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock_shared(hashtextextended($1, 0))")
        .bind(company_key(company.company_id))
        .execute(&mut *writing)
        .await
        .unwrap();

    let closing = {
        let pool = pool.clone();
        let company_id = company.company_id;
        let first = first.clone();
        tokio::spawn(async move {
            let company = Company {
                pool: pool.clone(),
                company_id,
                closes: PgPeriodCloseRepository::new(pool.clone()),
                months: PgMonthCloseRepository::new(pool),
            };
            company.close(&first, JULY).await
        })
    };
    wait_for_a_lock(&pool).await;
    sqlx::query(
        "INSERT INTO finance.accounts
           (id, company_id, name, kind, opening_balance, opening_on, version, created_at)
         VALUES (gen_random_uuid(), $1, 'Nova', 'cash', 0, '2026-07-10', 1, now())",
    )
    .bind(company.company_id)
    .execute(&mut *writing)
    .await
    .unwrap();
    writing.commit().await.unwrap();

    assert_eq!(bounded(closing).await.unwrap(), CloseWrite::Closed);
    assert!(company.live_month(JULY).await.is_none());
}

#[sqlx::test(migrations = false)]
async fn a_new_account_waits_for_the_closer_holding_the_company_key_and_then_is_refused(
    pool: PgPool,
) {
    let company = Company::new(&pool).await;
    let first = company.account("Caixa", Some(JULY)).await;
    let mut holder = pool.acquire().await.unwrap();
    let mut holding = holder.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM finance.accounts WHERE id = $1 FOR SHARE")
        .bind(first.id())
        .execute(&mut *holding)
        .await
        .unwrap();
    let closing = {
        let pool = pool.clone();
        let company_id = company.company_id;
        let first = first.clone();
        tokio::spawn(async move {
            let company = Company {
                pool: pool.clone(),
                company_id,
                closes: PgPeriodCloseRepository::new(pool.clone()),
                months: PgMonthCloseRepository::new(pool),
            };
            company.close(&first, JULY).await
        })
    };
    wait_for_a_lock(&pool).await;

    assert!(!key_is_free(&pool, &company_key(company.company_id)).await);
    assert!(!key_is_free(&pool, &period_key(company.company_id, date(JULY))).await);
    let late = Account::new(
        company.company_id,
        "Nova",
        AccountKind::Cash,
        None,
        0,
        date("2026-07-10"),
    )
    .unwrap();
    let inserting = {
        let pool = pool.clone();
        let late = late.clone();
        tokio::spawn(async move {
            let mut changes = Changes::audited(action("finance.test", late.id()));
            changes.periods.push(PeriodTouch::from_month(
                late.company_id(),
                late.opening_on(),
            ));
            changes.accounts.push(Stored::New(late));
            PgUnitOfWork::new(pool).commit(changes).await
        })
    };
    tokio::time::sleep(Duration::from_millis(200)).await;
    holding.rollback().await.unwrap();

    assert_eq!(bounded(closing).await.unwrap(), CloseWrite::ClosedWithMonth);
    let refused = bounded(inserting).await;
    assert!(
        matches!(refused, Err(RepositoryError::PeriodClosed { month, .. }) if month == date(JULY)),
        "{refused:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn an_opening_change_holding_the_company_key_lets_the_account_close_finish_without_conflict(
    pool: PgPool,
) {
    let company = Company::new(&pool).await;
    let first = company.account("Caixa", Some(JULY)).await;
    let mut writer = pool.acquire().await.unwrap();
    let mut writing = writer.begin().await.unwrap();
    sqlx::query("SET LOCAL lock_timeout = '3s'")
        .execute(&mut *writing)
        .await
        .unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock_shared(hashtextextended($1, 0))")
        .bind(company_key(company.company_id))
        .execute(&mut *writing)
        .await
        .unwrap();
    let closing = {
        let pool = pool.clone();
        let company_id = company.company_id;
        let first = first.clone();
        tokio::spawn(async move {
            let company = Company {
                pool: pool.clone(),
                company_id,
                closes: PgPeriodCloseRepository::new(pool.clone()),
                months: PgMonthCloseRepository::new(pool),
            };
            company.close(&first, JULY).await
        })
    };
    wait_for_a_lock(&pool).await;

    sqlx::query("UPDATE finance.accounts SET opening_on = '2026-01-02' WHERE id = $1")
        .bind(first.id())
        .execute(&mut *writing)
        .await
        .expect("the closer must not hold the account row while it waits for the company key");
    writing.commit().await.unwrap();

    assert_eq!(bounded(closing).await.unwrap(), CloseWrite::ClosedWithMonth);
}

#[sqlx::test(migrations = false)]
async fn two_closes_of_the_last_accounts_at_once_close_the_month_once(pool: PgPool) {
    let company = Company::new(&pool).await;
    let first = company.account("Caixa", Some(JULY)).await;
    let second = company.account("Caixa da balança", Some(JULY)).await;

    let (one, two) = tokio::join!(company.close(&first, JULY), company.close(&second, JULY));

    let mut written = [one.unwrap(), two.unwrap()];
    written.sort_by_key(|write| *write == CloseWrite::ClosedWithMonth);
    assert_eq!(written, [CloseWrite::Closed, CloseWrite::ClosedWithMonth]);
    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.month_closes WHERE company_id = $1 AND month = $2",
    )
    .bind(company.company_id)
    .bind(date(JULY))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 1);
}

#[sqlx::test(migrations = false)]
async fn fechar_mes_waits_for_an_account_reopen_and_then_names_the_reopened_account(pool: PgPool) {
    let company = Company::new(&pool).await;
    let first = company.account("Caixa", Some(JULY)).await;
    let close_id = company.raw_close(&first, JULY).await;
    let mut reopener = pool.acquire().await.unwrap();
    let mut reopening = reopener.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(period_key(company.company_id, date(JULY)))
        .execute(&mut *reopening)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE finance.account_period_closes
         SET reopened_by = gen_random_uuid(), reopened_at = now(), reopen_reason = $2,
             reopen_cause = 'account'
         WHERE id = $1",
    )
    .bind(close_id)
    .bind(REASON)
    .execute(&mut *reopening)
    .await
    .unwrap();
    let closing = {
        let pool = pool.clone();
        let company_id = company.company_id;
        tokio::spawn(async move {
            let company = Company {
                pool: pool.clone(),
                company_id,
                closes: PgPeriodCloseRepository::new(pool.clone()),
                months: PgMonthCloseRepository::new(pool),
            };
            company.close_month(JULY).await
        })
    };
    wait_for_a_lock(&pool).await;
    reopening.commit().await.unwrap();

    assert_eq!(
        bounded(closing).await.unwrap(),
        MonthCloseWrite::OpenAccounts(vec![(first.id(), "Caixa".to_string())])
    );
    assert!(company.live_month(JULY).await.is_none());
}

#[sqlx::test(migrations = false)]
async fn an_account_reopen_waits_for_fechar_mes_and_then_answers_conflict(pool: PgPool) {
    let company = Company::new(&pool).await;
    let first = company.account("Caixa", Some(JULY)).await;
    company.raw_close(&first, JULY).await;
    let expected = company
        .closes
        .reopen_set(company.company_id, first.id(), date(JULY))
        .await
        .unwrap();
    let mut closer = pool.acquire().await.unwrap();
    let mut closing = closer.begin().await.unwrap();
    hold_month_close_keys(&mut closing, company.company_id, date(JULY))
        .await
        .unwrap();
    insert_month_close(
        &mut closing,
        &company.new_month_close(JULY),
        MonthCloseCause::Manual,
    )
    .await
    .unwrap();
    let reopening = {
        let pool = pool.clone();
        let reopen = AccountReopen {
            company_id: company.company_id,
            account_id: first.id(),
            month: date(JULY),
            reopened_by: Uuid::now_v7(),
            reopened_at: shared_kernel::now(),
            reason: ReopenReason::parse(REASON).unwrap(),
        };
        tokio::spawn(async move {
            PgPeriodCloseRepository::new(pool)
                .reopen_period(
                    &reopen,
                    &expected,
                    &action("finance.account_period.reopen", Uuid::now_v7()),
                    &[],
                )
                .await
        })
    };
    wait_for_a_lock(&pool).await;
    closing.commit().await.unwrap();

    let reopened = bounded(reopening).await;
    assert!(
        matches!(reopened, Err(RepositoryError::Conflict(_))),
        "{reopened:?}"
    );
    assert!(company.live_month(JULY).await.is_some());
}

#[sqlx::test(migrations = false)]
async fn a_removed_account_with_movement_never_blocks_fechar_mes(pool: PgPool) {
    let company = Company::new(&pool).await;
    let first = company.account("Caixa", Some(JULY)).await;
    let gone = company.account("Caixa antigo", Some(JULY)).await;
    let category = Category::new(company.company_id, "Tarifas", CategoryKind::Expense).unwrap();
    let transaction = Transaction::new(TransactionDraft {
        company_id: company.company_id,
        account_id: gone.id(),
        direction: CashDirection::Out,
        amount: 500,
        occurred_on: date("2026-07-10"),
        description: "Tarifa",
        origin: TransactionOrigin::Manual(category.id()),
    })
    .unwrap();
    let mut changes = Changes::audited(action("finance.test", transaction.id()));
    changes.categories.push(Stored::New(category));
    changes.transactions.push(Stored::New(transaction));
    assert!(
        PgUnitOfWork::new(pool.clone())
            .commit(changes)
            .await
            .unwrap()
    );
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(gone.id())
        .execute(&pool)
        .await
        .unwrap();
    company.raw_close(&first, JULY).await;

    assert_eq!(
        company.close_month(JULY).await.unwrap(),
        MonthCloseWrite::Closed
    );
    let record = company
        .months
        .record(company.company_id, date(JULY))
        .await
        .unwrap();
    assert!(record.accounts.iter().all(|found| found.id != gone.id()));
}

#[sqlx::test(migrations = false)]
async fn a_settings_change_waits_for_a_closer_holding_the_company_key_without_holding_the_row(
    pool: PgPool,
) {
    let company = Company::new(&pool).await;
    let account = company.account("Caixa", None).await;
    let mut closer = pool.acquire().await.unwrap();
    let mut closing = closer.begin().await.unwrap();
    hold_month_close_keys(&mut closing, company.company_id, date(JULY))
        .await
        .unwrap();
    let changing = {
        let pool = pool.clone();
        let company_id = company.company_id;
        let account_id = account.id();
        tokio::spawn(async move {
            PgPeriodCloseRepository::new(pool)
                .save_close_settings(
                    &CloseSettingsChange {
                        company_id,
                        account_id,
                        statement_mode: StatementMode::WithoutStatement,
                        first_close_month: Some(date(JULY)),
                        version: 0,
                        leaves_statement: false,
                        updated_by: Uuid::now_v7(),
                        updated_at: shared_kernel::now(),
                    },
                    &action("finance.account_close_settings.update", account_id),
                )
                .await
        })
    };
    wait_for_a_lock(&pool).await;

    let free: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM finance.accounts WHERE id = $1 FOR UPDATE NOWAIT")
            .bind(account.id())
            .fetch_optional(&mut *closing)
            .await
            .expect("the settings change must not hold the account row while it waits for the key");
    assert_eq!(free, Some(account.id()));
    closing.commit().await.unwrap();

    assert_eq!(bounded(changing).await.unwrap(), SettingsWrite::Saved);
}

async fn audit_payloads(pool: &PgPool, name: &str) -> Vec<serde_json::Value> {
    sqlx::query_scalar(
        "SELECT payload->'payload' FROM outbox.events
         WHERE event_type = 'ActionPerformed' AND payload->'payload'->>'action' = $1
         ORDER BY id",
    )
    .bind(name)
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_month_audits_carry_their_cause_the_account_and_the_reason_as_personal(pool: PgPool) {
    let company = Company::new(&pool).await;
    let only = company.account("Caixa", Some(JULY)).await;
    assert_eq!(
        company.close(&only, JULY).await.unwrap(),
        CloseWrite::ClosedWithMonth
    );
    let (month_id, _, _) = company.live_month(JULY).await.unwrap();
    let reopen = company.reopen(month_id, JULY);
    let personal = vec!["/reason"];
    let reopen_action = ActionPerformed::new(
        &Caller::system(None),
        "finance.month_period.reopen",
        "month_close",
        month_id,
    )
    .after(serde_json::json!({
        "month": "2026-07",
        "cause": "month_reopen",
        "reason": reopen.reason.as_str(),
    }))
    .personal_fields(personal);
    company
        .months
        .reopen_month(&reopen, &reopen_action, &[])
        .await
        .unwrap();
    let manual = company.new_month_close(JULY);
    let manual_action = ActionPerformed::new(
        &Caller::system(None),
        "finance.month_period.close",
        "month_close",
        manual.id,
    )
    .after(serde_json::json!({"month": "2026-07", "cause": "manual"}));
    company
        .months
        .close_month(&manual, &manual_action, &[])
        .await
        .unwrap();

    let closes = audit_payloads(&pool, "finance.month_period.close").await;
    let reopens = audit_payloads(&pool, "finance.month_period.reopen").await;

    assert_eq!(closes.len(), 2);
    assert_eq!(closes[1]["after"]["cause"], "manual");
    assert_eq!(reopens.len(), 1);
    assert_eq!(reopens[0]["after"]["cause"], "month_reopen");
    assert_eq!(
        reopens[0]["personal_fields"],
        serde_json::json!(["/reason"])
    );
    assert_eq!(reopens[0]["entity_id"], serde_json::json!(month_id));
    assert!(
        !closes
            .iter()
            .any(|close| close.to_string().contains(REASON))
    );
}

#[sqlx::test(migrations = false)]
async fn the_automatic_month_audit_names_its_cause_and_the_account(pool: PgPool) {
    let company = Company::new(&pool).await;
    let only = company.account("Caixa", Some(JULY)).await;
    let expected = company.new_month_close(JULY);
    let intent_id = expected.id;
    let mut conn = pool.acquire().await.unwrap();
    let snapshot = current_snapshot(&mut conn, company.company_id, only.id(), "cash", date(JULY))
        .await
        .unwrap();
    drop(conn);
    let close = NewAccountClose {
        id: Uuid::now_v7(),
        company_id: company.company_id,
        account_id: only.id(),
        month: date(JULY),
        closed_by: Uuid::now_v7(),
        closed_at: shared_kernel::now(),
        system_balance: snapshot.system_balance,
        compared_balance: snapshot.system_balance,
        compared_source: ComparedSource::Counted,
        statement_id: None,
        statement_sha256: None,
        matched_lines: 0,
    };
    let intent = MonthCloseIntent {
        id: intent_id,
        action: ActionPerformed::new(
            &Caller::system(None),
            "finance.month_period.close",
            "month_close",
            intent_id,
        )
        .after(serde_json::json!({
            "month": "2026-07",
            "cause": "last_account",
            "account_id": only.id(),
        })),
        events: Vec::new(),
    };

    let written = company
        .closes
        .close_period(
            &close,
            &snapshot,
            &intent,
            &action("finance.account_period.close", close.id),
            &[],
        )
        .await
        .unwrap();

    assert_eq!(written, CloseWrite::ClosedWithMonth);
    let audits = audit_payloads(&pool, "finance.month_period.close").await;
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0]["entity_id"], serde_json::json!(intent_id));
    assert_eq!(audits[0]["after"]["cause"], "last_account");
    assert_eq!(
        audits[0]["after"]["account_id"],
        serde_json::json!(only.id())
    );
    let (stored_id, cause, _) = company.live_month(JULY).await.unwrap();
    assert_eq!((stored_id, cause.as_str()), (intent_id, "last_account"));
}

async fn insert_account_opened(company: &Company, on: &str) -> Result<bool, RepositoryError> {
    let account = Account::new(
        company.company_id,
        &format!("Conta {on}"),
        AccountKind::Cash,
        None,
        0,
        date(on),
    )
    .unwrap();
    let mut changes = Changes::audited(action("finance.test", account.id()));
    changes.periods.push(PeriodTouch::from_month(
        account.company_id(),
        account.opening_on(),
    ));
    changes.accounts.push(Stored::New(account));
    PgUnitOfWork::new(company.pool.clone())
        .commit(changes)
        .await
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_refuses_an_account_opened_in_or_before_it_until_the_month_is_reopened(
    pool: PgPool,
) {
    let company = Company::new(&pool).await;
    assert_eq!(
        company.close_month(JULY).await.unwrap(),
        MonthCloseWrite::Closed
    );

    let in_the_month = insert_account_opened(&company, "2026-07-20").await;
    let before = insert_account_opened(&company, "2026-03-05").await;
    let after = insert_account_opened(&company, "2026-08-02").await;
    let other = Company::new(&pool).await;
    let elsewhere = insert_account_opened(&other, "2026-07-20").await;

    for refused in [&in_the_month, &before] {
        assert!(
            matches!(refused, Err(RepositoryError::PeriodClosed { month, .. }) if *month == date(JULY)),
            "{refused:?}"
        );
    }
    assert!(after.unwrap());
    assert!(elsewhere.unwrap());
    let (id, _, _) = company.live_month(JULY).await.unwrap();
    let reopen = company.reopen(id, JULY);
    company
        .months
        .reopen_month(&reopen, &action("finance.month_period.reopen", id), &[])
        .await
        .unwrap();

    assert!(insert_account_opened(&company, "2026-07-21").await.unwrap());
}

#[sqlx::test(migrations = false)]
async fn an_account_less_write_in_a_closed_month_is_refused_and_a_reopened_month_accepts_it(
    pool: PgPool,
) {
    let company = Company::new(&pool).await;
    company.close_month(JULY).await.unwrap();
    let write = |on: &'static str| {
        let pool = pool.clone();
        let company_id = company.company_id;
        async move {
            let mut changes = Changes::audited(action("finance.test", Uuid::now_v7()));
            changes
                .periods
                .push(PeriodTouch::month(company_id, date(on)));
            PgUnitOfWork::new(pool).commit(changes).await
        }
    };

    let refused = write("2026-07-15").await;
    let later = write("2026-08-15").await;
    let (id, _, _) = company.live_month(JULY).await.unwrap();
    company
        .months
        .reopen_month(
            &company.reopen(id, JULY),
            &action("finance.month_period.reopen", id),
            &[],
        )
        .await
        .unwrap();
    let reopened = write("2026-07-15").await;

    assert!(
        matches!(refused, Err(RepositoryError::PeriodClosed { month, .. }) if month == date(JULY)),
        "{refused:?}"
    );
    assert!(later.is_ok());
    assert!(reopened.is_ok(), "{reopened:?}");
}

#[sqlx::test(migrations = false)]
async fn fechar_mes_waits_for_an_account_being_removed_and_then_does_not_count_it(pool: PgPool) {
    let company = Company::new(&pool).await;
    let closed = company.account("Fechada", Some(JULY)).await;
    let leaving = company.account("Saindo", Some(JULY)).await;
    company.raw_close(&closed, JULY).await;
    assert!(matches!(
        company.close_month(JULY).await.unwrap(),
        MonthCloseWrite::OpenAccounts(_)
    ));
    let mut remover = pool.acquire().await.unwrap();
    let mut removing = remover.begin().await.unwrap();
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(leaving.id())
        .execute(&mut *removing)
        .await
        .unwrap();

    let closing = {
        let pool = pool.clone();
        let company_id = company.company_id;
        tokio::spawn(async move {
            let company = Company {
                pool: pool.clone(),
                company_id,
                closes: PgPeriodCloseRepository::new(pool.clone()),
                months: PgMonthCloseRepository::new(pool),
            };
            company.close_month(JULY).await
        })
    };
    wait_for_a_lock(&pool).await;
    removing.commit().await.unwrap();

    assert_eq!(bounded(closing).await.unwrap(), MonthCloseWrite::Closed);
    assert!(company.live_month(JULY).await.is_some());
}

#[sqlx::test(migrations = false)]
async fn an_account_removal_waits_for_fechar_mes_holding_the_account_row_share_lock(pool: PgPool) {
    let company = Company::new(&pool).await;
    let open = company.account("Aberta", Some(JULY)).await;
    let mut closer = pool.acquire().await.unwrap();
    let mut closing = closer.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM finance.accounts WHERE id = $1 FOR SHARE")
        .bind(open.id())
        .execute(&mut *closing)
        .await
        .unwrap();
    let removing = {
        let pool = pool.clone();
        let id = open.id();
        tokio::spawn(async move {
            sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
                .bind(id)
                .execute(&pool)
                .await
        })
    };
    wait_for_a_lock(&pool).await;

    closing.rollback().await.unwrap();

    bounded(removing).await.unwrap();
    assert!(matches!(
        company.close_month(JULY).await.unwrap(),
        MonthCloseWrite::Closed
    ));
}
