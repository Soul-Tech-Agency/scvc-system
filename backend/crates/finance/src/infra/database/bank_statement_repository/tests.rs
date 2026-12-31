use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::*;
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::fixtures::{date, inbox};
use crate::enterprise::entities::bank_statement::StatementUpload;
use crate::enterprise::statement::ofx::parse;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::repositories;
use crate::infra::database::testing::migrate;

const SAMPLE: &[u8] =
    include_bytes!("../../../../tests/fixtures/ofx/sicredi-2026-07-single-fee.ofx");
const TRANSACTION: &str = "<STMTTRN>\n<TRNTYPE>DEBIT</TRNTYPE>\n<DTPOSTED>20260727000000[-3:GMT]</DTPOSTED>\n<TRNAMT>-47.00</TRNAMT>\n<FITID>90000000017</FITID>\n<REFNUM>90000000017</REFNUM>\n<MEMO>CESTA DE RELACIONAMENTO-          </MEMO>\n</STMTTRN>\n";

struct Pg {
    pool: PgPool,
    repository: PgBankStatementRepository,
    company_id: Uuid,
    account: Account,
}

fn action(id: Uuid) -> ActionPerformed {
    ActionPerformed::new(&Caller::system(None), "finance.test", "bank_statement", id)
}

fn file(extra: &[(&str, &str, &str)]) -> Vec<u8> {
    let list: String = extra
        .iter()
        .map(|(fitid, posted, amount)| {
            TRANSACTION
                .replace("90000000017", fitid)
                .replace("20260727", posted)
                .replace("-47.00", amount)
        })
        .collect();
    String::from_utf8(SAMPLE.to_vec())
        .unwrap()
        .replacen(TRANSACTION, &format!("{TRANSACTION}{list}"), 1)
        .into_bytes()
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let company_id = Uuid::now_v7();
        let account = Account::new(
            company_id,
            "Sicredi",
            AccountKind::Bank,
            Some(BankDetails::new("748", "0101", "23456-7").unwrap()),
            0,
            date("2026-01-01"),
        )
        .unwrap();
        let mut changes = Changes::audited(action(account.id()));
        changes.accounts.push(Stored::New(account.clone()));
        assert!(
            repositories(pool)
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
        Self {
            pool: pool.clone(),
            repository: PgBankStatementRepository::new(pool.clone()),
            company_id,
            account,
        }
    }

    fn statement(&self, bytes: &[u8]) -> BankStatement {
        BankStatement::read(
            StatementUpload {
                company_id: self.company_id,
                account_id: self.account.id(),
                month: date("2026-07-01"),
                sha256: [bytes.len() as u8; 32],
                size_bytes: bytes.len(),
                uploaded_by: Uuid::now_v7(),
                uploaded_at: shared_kernel::now(),
            },
            parse(bytes).unwrap(),
        )
        .unwrap()
    }

    async fn stored(&self) -> BankStatement {
        self.repository
            .find(self.company_id, self.account.id(), date("2026-07-01"))
            .await
            .unwrap()
            .unwrap()
    }

    async fn count(&self, table: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM finance.{table} WHERE company_id = $1"
        )))
        .bind(self.company_id)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn close(&self, month: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.account_period_closes
               (id, company_id, account_id, month, closed_by, closed_at, system_balance,
                compared_balance, compared_source, matched_lines)
             VALUES ($1, $2, $3, $4, $5, now(), 0, 0, 'counted', 0)",
        )
        .bind(id)
        .bind(self.company_id)
        .bind(self.account.id())
        .bind(date(month))
        .bind(Uuid::now_v7())
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    async fn add_match(&self, statement: &BankStatement, fitids: &[&str]) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.statement_matches
               (id, company_id, statement_id, account_id, month, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, now())",
        )
        .bind(id)
        .bind(self.company_id)
        .bind(statement.id())
        .bind(self.account.id())
        .bind(statement.month())
        .bind(Uuid::now_v7())
        .execute(&self.pool)
        .await
        .unwrap();
        for fitid in fitids {
            let line = statement
                .lines()
                .iter()
                .find(|line| line.fitid == *fitid)
                .unwrap();
            sqlx::query(
                "INSERT INTO finance.statement_match_lines (match_id, line_id, company_id)
                 VALUES ($1, $2, $3)",
            )
            .bind(id)
            .bind(line.id)
            .bind(self.company_id)
            .execute(&self.pool)
            .await
            .unwrap();
        }
        sqlx::query(
            "INSERT INTO finance.statement_match_transactions (match_id, transaction_id, company_id)
             VALUES ($1, $2, $3)",
        )
        .bind(id)
        .bind(Uuid::now_v7())
        .bind(self.company_id)
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }
}

#[sqlx::test(migrations = false)]
async fn stores_and_reads_back_a_statement_with_its_file_and_audit(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let statement = pg.statement(SAMPLE);
    let write = pg
        .repository
        .create(&statement, SAMPLE, &action(statement.id()))
        .await
        .unwrap();
    assert_eq!(write, StatementWrite::Done(()));
    assert_eq!(pg.stored().await, statement);
    let content: Vec<u8> =
        sqlx::query_scalar("SELECT content FROM finance.bank_statement_files WHERE id = $1")
            .bind(statement.file_id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(content, SAMPLE);
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'
           AND payload->'payload'->>'entity_id' = $1",
    )
    .bind(statement.id().to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, 1);
}

#[sqlx::test(migrations = false)]
async fn reads_the_account_mode_from_its_close_settings(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let found = pg
        .repository
        .account(pg.company_id, pg.account.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.mode, StatementMode::WithStatement);
    sqlx::query(
        "INSERT INTO finance.account_close_settings
           (account_id, company_id, statement_mode, updated_by, updated_at)
         VALUES ($1, $2, 'without_statement', $3, now())",
    )
    .bind(pg.account.id())
    .bind(pg.company_id)
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    let found = pg
        .repository
        .account(pg.company_id, pg.account.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.mode, StatementMode::WithoutStatement);
    assert!(
        pg.repository
            .account(Uuid::now_v7(), pg.account.id())
            .await
            .unwrap()
            .is_none()
    );
    let banks = pg.repository.bank_accounts(pg.company_id).await.unwrap();
    assert_eq!(banks.len(), 1);
    assert_eq!(banks[0].1.bank_code(), "748");
}

#[sqlx::test(migrations = false)]
async fn a_second_statement_of_the_same_month_conflicts(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let first = pg.statement(SAMPLE);
    pg.repository
        .create(&first, SAMPLE, &action(first.id()))
        .await
        .unwrap();
    let second = pg.statement(SAMPLE);
    let refused = pg
        .repository
        .create(&second, SAMPLE, &action(second.id()))
        .await;
    assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
    assert_eq!(pg.count("bank_statement_files").await, 1);
}

#[sqlx::test(migrations = false)]
async fn refuses_every_statement_write_under_a_closed_horizon_writing_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let statement = pg.statement(SAMPLE);
    pg.repository
        .create(&statement, SAMPLE, &action(statement.id()))
        .await
        .unwrap();
    pg.close("2026-08-01").await;
    let fresh = pg.statement(&file(&[("B1", "20260710", "8.00")]));
    let blocked = pg.statement(SAMPLE);
    assert_eq!(
        pg.repository
            .create(&blocked, SAMPLE, &action(blocked.id()))
            .await
            .unwrap(),
        StatementWrite::PeriodClosed
    );
    let fresh = fresh.replacing(&statement);
    assert_eq!(
        pg.repository
            .replace(
                &fresh,
                &file(&[("B1", "20260710", "8.00")]),
                &action(fresh.id())
            )
            .await
            .unwrap(),
        StatementWrite::PeriodClosed
    );
    assert_eq!(
        pg.repository
            .save_balance(&statement, &action(statement.id()))
            .await
            .unwrap(),
        StatementWrite::PeriodClosed
    );
    assert_eq!(pg.stored().await, statement);
    assert_eq!(pg.count("bank_statement_files").await, 1);
    assert_eq!(pg.count("bank_statement_lines").await, 1);
}

#[sqlx::test(migrations = false)]
async fn an_earlier_close_leaves_a_later_month_open(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.close("2026-06-01").await;
    let statement = pg.statement(SAMPLE);
    assert_eq!(
        pg.repository
            .create(&statement, SAMPLE, &action(statement.id()))
            .await
            .unwrap(),
        StatementWrite::Done(())
    );
}

#[sqlx::test(migrations = false)]
async fn a_replace_keeps_matches_whose_lines_remain_and_drops_the_others(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let first_bytes = file(&[("B1", "20260710", "8.00"), ("C1", "20260705", "-3.00")]);
    let first = pg.statement(&first_bytes);
    pg.repository
        .create(&first, &first_bytes, &action(first.id()))
        .await
        .unwrap();
    let kept = pg.add_match(&first, &["90000000017"]).await;
    let dropped = pg.add_match(&first, &["B1", "C1"]).await;
    let excluded_line = first.lines().iter().find(|l| l.fitid == "B1").unwrap().id;
    sqlx::query(
        "INSERT INTO finance.statement_auto_exclusions
           (statement_id, line_id, transaction_id, company_id, created_by, created_at)
         VALUES ($1, $2, $3, $4, $5, now())",
    )
    .bind(first.id())
    .bind(excluded_line)
    .bind(Uuid::now_v7())
    .bind(pg.company_id)
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    let second_bytes = file(&[("B1", "20260710", "8.00"), ("C1", "20260705", "-4.00")]);
    let second = pg.statement(&second_bytes).replacing(&first);
    let write = pg
        .repository
        .replace(&second, &second_bytes, &action(second.id()))
        .await
        .unwrap();
    let StatementWrite::Done(listed) = write else {
        panic!("expected a replace");
    };
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].match_id, dropped);
    assert_eq!(listed[0].posted_on, date("2026-07-05"));
    assert_eq!(listed[0].total, 500);
    assert_eq!(listed[0].line_count, 2);
    let stored = pg.stored().await;
    assert_eq!(stored.version(), 1);
    assert_eq!(stored.file_id(), second.file_id());
    assert_eq!(stored.lines(), second.lines());
    let matches: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT match_id, line_id FROM finance.statement_match_lines WHERE company_id = $1",
    )
    .bind(pg.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let kept_line = second
        .lines()
        .iter()
        .find(|l| l.fitid == "90000000017")
        .unwrap()
        .id;
    assert_eq!(matches, vec![(kept, kept_line)]);
    assert_eq!(pg.count("statement_matches").await, 1);
    assert_eq!(pg.count("statement_match_transactions").await, 1);
    let exclusion: Uuid = sqlx::query_scalar(
        "SELECT line_id FROM finance.statement_auto_exclusions WHERE company_id = $1",
    )
    .bind(pg.company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        exclusion,
        second.lines().iter().find(|l| l.fitid == "B1").unwrap().id
    );
    assert_eq!(pg.count("bank_statement_files").await, 1);
    assert_eq!(pg.count("bank_statement_lines").await, 3);
}

#[sqlx::test(migrations = false)]
async fn a_replace_or_a_balance_with_a_stale_version_conflicts(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let bytes = file(&[]);
    let first = pg.statement(&bytes);
    pg.repository
        .create(&first, &bytes, &action(first.id()))
        .await
        .unwrap();
    let other = file(&[("B1", "20260710", "8.00")]);
    let fresh = pg.statement(&other).replacing(&first);
    pg.repository
        .replace(&fresh, &other, &action(fresh.id()))
        .await
        .unwrap();
    let stale = pg.statement(&bytes).replacing(&first);
    assert!(matches!(
        pg.repository
            .replace(&stale, &bytes, &action(stale.id()))
            .await,
        Err(RepositoryError::Conflict(_))
    ));
    assert!(matches!(
        pg.repository
            .save_balance(&first, &action(first.id()))
            .await,
        Err(RepositoryError::Conflict(_))
    ));
    assert_eq!(pg.stored().await.version(), 1);
    assert_eq!(pg.count("bank_statement_files").await, 1);
}

#[sqlx::test(migrations = false)]
async fn saves_a_typed_balance(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let bytes = String::from_utf8(SAMPLE.to_vec())
        .unwrap()
        .replacen("<DTASOF>20260731", "<DTASOF>20260730", 1)
        .into_bytes();
    let statement = pg.statement(&bytes);
    pg.repository
        .create(&statement, &bytes, &action(statement.id()))
        .await
        .unwrap();
    let mut typed = pg.stored().await;
    typed
        .type_balance(11_880_000, Uuid::now_v7(), shared_kernel::now())
        .unwrap();
    assert_eq!(
        pg.repository
            .save_balance(&typed, &action(typed.id()))
            .await
            .unwrap(),
        StatementWrite::Done(())
    );
    let stored = pg.stored().await;
    assert_eq!(stored.typed(), typed.typed());
    assert_eq!(stored.version(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_removes_the_statements(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let bytes = file(&[("B1", "20260710", "8.00")]);
    let statement = pg.statement(&bytes);
    pg.repository
        .create(&statement, &bytes, &action(statement.id()))
        .await
        .unwrap();
    pg.add_match(&statement, &["B1"]).await;
    sqlx::query(
        "INSERT INTO finance.account_close_settings
           (account_id, company_id, statement_mode, updated_by, updated_at)
         VALUES ($1, $2, 'with_statement', $3, now())",
    )
    .bind(pg.account.id())
    .bind(pg.company_id)
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    let purged = PgCompanyDataRepository::new(pool.clone())
        .purge(
            pg.company_id,
            &action(pg.company_id),
            &inbox("finance.company_purged"),
        )
        .await
        .unwrap();
    assert!(purged);
    for table in [
        "statement_match_lines",
        "statement_match_transactions",
        "statement_matches",
        "bank_statement_lines",
        "bank_statements",
        "bank_statement_files",
        "account_close_settings",
        "accounts",
    ] {
        assert_eq!(pg.count(table).await, 0, "{table}");
    }
}

async fn sqlstate(pool: &PgPool, statement: &str, id: Uuid) -> Option<String> {
    sqlx::query(sqlx::AssertSqlSafe(statement.to_string()))
        .bind(id)
        .execute(pool)
        .await
        .err()
        .and_then(|error| {
            error
                .as_database_error()
                .and_then(|database| database.code().map(|code| code.into_owned()))
        })
}

#[sqlx::test(migrations = false)]
async fn an_account_close_is_append_only(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let id = pg.close("2026-07-01").await;
    let refused = [
        "UPDATE finance.account_period_closes SET system_balance = 1 WHERE id = $1",
        "UPDATE finance.account_period_closes SET reopened_by = gen_random_uuid(),
           reopened_at = now(), reopen_reason = 'Motivo bem claro', reopen_cause = 'account',
           compared_balance = 9 WHERE id = $1",
        "DELETE FROM finance.account_period_closes WHERE id = $1",
    ];
    for statement in refused {
        assert_eq!(
            sqlstate(&pool, statement, id).await.as_deref(),
            Some("SC002"),
            "{statement}"
        );
    }
    let reopen = "UPDATE finance.account_period_closes SET reopened_by = gen_random_uuid(),
        reopened_at = now(), reopen_reason = 'Motivo bem claro', reopen_cause = 'account'
        WHERE id = $1";
    assert_eq!(sqlstate(&pool, reopen, id).await, None);
    assert_eq!(sqlstate(&pool, reopen, id).await.as_deref(), Some("SC002"));
    let truncate = sqlx::query("TRUNCATE finance.account_period_closes")
        .execute(&pool)
        .await
        .unwrap_err();
    assert_eq!(
        truncate.as_database_error().unwrap().code().as_deref(),
        Some("SC002")
    );
    assert_eq!(pg.count("account_period_closes").await, 1);
}

#[sqlx::test(migrations = false)]
async fn an_account_close_is_deleted_only_by_its_company_purge_transaction(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let id = pg.close("2026-07-01").await;
    let mut other = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('finance.purging_company', $1 || ':' || txid_current(), true)")
        .bind(Uuid::now_v7().to_string())
        .execute(&mut *other)
        .await
        .unwrap();
    let refused = sqlx::query("DELETE FROM finance.account_period_closes WHERE id = $1")
        .bind(id)
        .execute(&mut *other)
        .await
        .unwrap_err();
    assert_eq!(
        refused.as_database_error().unwrap().code().as_deref(),
        Some("SC002")
    );
    other.rollback().await.unwrap();
    let mut purge = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('finance.purging_company', $1 || ':' || txid_current(), true)")
        .bind(pg.company_id.to_string())
        .execute(&mut *purge)
        .await
        .unwrap();
    sqlx::query("DELETE FROM finance.account_period_closes WHERE id = $1")
        .bind(id)
        .execute(&mut *purge)
        .await
        .unwrap();
    purge.commit().await.unwrap();
    assert_eq!(pg.count("account_period_closes").await, 0);
}

#[sqlx::test(migrations = false)]
async fn only_one_live_close_per_account_and_month(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.close("2026-07-01").await;
    let second = sqlx::query(
        "INSERT INTO finance.account_period_closes
           (id, company_id, account_id, month, closed_by, closed_at, system_balance,
            compared_balance, compared_source, matched_lines)
         VALUES ($1, $2, $3, '2026-07-01', $4, now(), 0, 0, 'counted', 0)",
    )
    .bind(Uuid::now_v7())
    .bind(pg.company_id)
    .bind(pg.account.id())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(second.as_database_error().unwrap().is_unique_violation());
}

#[sqlx::test(migrations = false)]
async fn reads_are_scoped_to_the_company(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let statement = pg.statement(SAMPLE);
    pg.repository
        .create(&statement, SAMPLE, &action(statement.id()))
        .await
        .unwrap();
    let other = Uuid::now_v7();
    assert!(
        pg.repository
            .account(other, pg.account.id())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        pg.repository
            .find(other, pg.account.id(), date("2026-07-01"))
            .await
            .unwrap()
            .is_none()
    );
    assert!(pg.repository.bank_accounts(other).await.unwrap().is_empty());
    let own = pg.repository.bank_accounts(pg.company_id).await.unwrap();
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].0, pg.account.id());
}

#[sqlx::test(migrations = false)]
async fn a_write_for_an_account_of_another_company_is_refused_writing_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let foreign = BankStatement::read(
        StatementUpload {
            company_id: Uuid::now_v7(),
            account_id: pg.account.id(),
            month: date("2026-07-01"),
            sha256: [1; 32],
            size_bytes: SAMPLE.len(),
            uploaded_by: Uuid::now_v7(),
            uploaded_at: shared_kernel::now(),
        },
        parse(SAMPLE).unwrap(),
    )
    .unwrap();
    let refused = pg
        .repository
        .create(&foreign, SAMPLE, &action(foreign.id()))
        .await;
    assert!(refused.is_err());
    for table in [
        "bank_statements",
        "bank_statement_files",
        "bank_statement_lines",
    ] {
        let rows: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM finance.{table}"
        )))
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(rows, 0, "{table}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_succeeds_when_the_company_has_account_closes(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let statement = pg.statement(SAMPLE);
    pg.repository
        .create(&statement, SAMPLE, &action(statement.id()))
        .await
        .unwrap();
    pg.close("2026-06-01").await;
    let purged = PgCompanyDataRepository::new(pool.clone())
        .purge(
            pg.company_id,
            &action(pg.company_id),
            &inbox("finance.company_purged"),
        )
        .await
        .unwrap();
    assert!(purged);
    for table in ["account_period_closes", "bank_statements", "accounts"] {
        assert_eq!(pg.count(table).await, 0, "{table}");
    }
}

async fn waits_for_a_lock_then_refuses(pool: PgPool, blocker: &str) {
    let pg = Pg::new(&pool).await;
    let statement = pg.statement(SAMPLE);
    let mut holder = pool.begin().await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(blocker.to_string()))
        .bind(shared_kernel::period_lock::period_key(
            pg.company_id,
            date("2026-07-01"),
        ))
        .bind(pg.account.id())
        .execute(&mut *holder)
        .await
        .unwrap();
    let repository = PgBankStatementRepository::new(pool.clone());
    let pending = statement.clone();
    let write = tokio::spawn(async move {
        repository
            .create(&pending, SAMPLE, &action(pending.id()))
            .await
    });
    let mut waiting = 0_i64;
    for _ in 0..500 {
        waiting = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if waiting > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(waiting > 0, "the write did not wait for the lock");
    sqlx::query(
        "INSERT INTO finance.account_period_closes
           (id, company_id, account_id, month, closed_by, closed_at, system_balance,
            compared_balance, compared_source, matched_lines)
         VALUES ($1, $2, $3, '2026-07-01', $4, now(), 0, 0, 'counted', 0)",
    )
    .bind(Uuid::now_v7())
    .bind(pg.company_id)
    .bind(pg.account.id())
    .bind(Uuid::now_v7())
    .execute(&mut *holder)
    .await
    .unwrap();
    holder.commit().await.unwrap();
    assert_eq!(write.await.unwrap().unwrap(), StatementWrite::PeriodClosed);
    assert_eq!(pg.count("bank_statements").await, 0);
    assert_eq!(pg.count("bank_statement_files").await, 0);
    assert_eq!(pg.count("bank_statement_lines").await, 0);
}

#[sqlx::test(migrations = false)]
async fn an_upload_waits_for_a_closing_period_key_and_then_sees_the_close(pool: PgPool) {
    waits_for_a_lock_then_refuses(
        pool,
        "SELECT pg_advisory_xact_lock(hashtextextended($1, 0)), $2::uuid IS NOT NULL",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn an_upload_waits_for_a_closing_account_row_and_then_sees_the_close(pool: PgPool) {
    waits_for_a_lock_then_refuses(
        pool,
        "SELECT id, $1::text IS NOT NULL FROM finance.accounts WHERE id = $2 FOR NO KEY UPDATE",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn the_schema_refuses_rows_that_break_the_statement_checks(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let statement = pg.statement(SAMPLE);
    pg.repository
        .create(&statement, SAMPLE, &action(statement.id()))
        .await
        .unwrap();
    let id = statement.id();
    let company = pg.company_id;
    let attempts: Vec<(&str, String)> = vec![
        (
            "file of zero bytes",
            format!(
                "INSERT INTO finance.bank_statement_files (id, company_id, content, sha256, size_bytes)
                 VALUES (gen_random_uuid(), '{company}', ''::bytea, decode(repeat('00', 32), 'hex'), 0)"
            ),
        ),
        (
            "file over 2 MiB",
            format!(
                "INSERT INTO finance.bank_statement_files (id, company_id, content, sha256, size_bytes)
                 VALUES (gen_random_uuid(), '{company}', repeat('a', 2097153)::bytea, decode(repeat('00', 32), 'hex'), 2097153)"
            ),
        ),
        (
            "size that differs from the content",
            format!(
                "INSERT INTO finance.bank_statement_files (id, company_id, content, sha256, size_bytes)
                 VALUES (gen_random_uuid(), '{company}', 'abc'::bytea, decode(repeat('00', 32), 'hex'), 4)"
            ),
        ),
        (
            "sha256 of 31 bytes",
            format!(
                "INSERT INTO finance.bank_statement_files (id, company_id, content, sha256, size_bytes)
                 VALUES (gen_random_uuid(), '{company}', 'abc'::bytea, decode(repeat('00', 31), 'hex'), 3)"
            ),
        ),
        (
            "month that is not the 1st",
            format!("UPDATE finance.bank_statements SET month = '2026-07-02' WHERE id = '{id}'"),
        ),
        (
            "period that ends before it starts",
            format!(
                "UPDATE finance.bank_statements SET period_end = period_start - 1 WHERE id = '{id}'"
            ),
        ),
        (
            "typed balance without who typed it",
            format!("UPDATE finance.bank_statements SET typed_balance = 5 WHERE id = '{id}'"),
        ),
        (
            "ledger balance without its date",
            format!(
                "UPDATE finance.bank_statements SET ledger_balance = 5, ledger_balance_on = NULL WHERE id = '{id}'"
            ),
        ),
        (
            "format csv",
            format!("UPDATE finance.bank_statements SET format = 'csv' WHERE id = '{id}'"),
        ),
        (
            "negative line count",
            format!("UPDATE finance.bank_statements SET line_count_file = -1 WHERE id = '{id}'"),
        ),
        (
            "line of zero cents",
            format!(
                "UPDATE finance.bank_statement_lines SET amount = 0 WHERE statement_id = '{id}'"
            ),
        ),
        (
            "line without fitid",
            format!(
                "UPDATE finance.bank_statement_lines SET fitid = '' WHERE statement_id = '{id}'"
            ),
        ),
        (
            "fitid of 256 characters",
            format!(
                "UPDATE finance.bank_statement_lines SET fitid = repeat('x', 256) WHERE statement_id = '{id}'"
            ),
        ),
        (
            "memo of 256 characters",
            format!(
                "UPDATE finance.bank_statement_lines SET memo = repeat('x', 256) WHERE statement_id = '{id}'"
            ),
        ),
        (
            "line of another company's statement",
            format!(
                "INSERT INTO finance.bank_statement_lines
                   (id, company_id, statement_id, position, posted_on, amount, fitid, memo)
                 VALUES (gen_random_uuid(), gen_random_uuid(), '{id}', 9, '2026-07-01', 1, 'x', '')"
            ),
        ),
        (
            "statement pointing at the file of another company",
            format!(
                "UPDATE finance.bank_statements SET company_id = gen_random_uuid() WHERE id = '{id}'"
            ),
        ),
        (
            "second statement of the same account and month",
            format!(
                "INSERT INTO finance.bank_statements
                   (id, company_id, account_id, month, format, file_id, period_start, period_end,
                    line_count_file, uploaded_by, uploaded_at, retain_until)
                 SELECT gen_random_uuid(), company_id, account_id, month, format, file_id, period_start,
                        period_end, 0, uploaded_by, uploaded_at, retain_until
                 FROM finance.bank_statements WHERE id = '{id}'"
            ),
        ),
        (
            "close month that is not the 1st",
            format!(
                "INSERT INTO finance.account_period_closes
                   (id, company_id, account_id, month, closed_by, closed_at, system_balance,
                    compared_balance, compared_source, matched_lines)
                 VALUES (gen_random_uuid(), '{company}', '{}', '2026-07-05', gen_random_uuid(), now(), 0, 0, 'counted', 0)",
                pg.account.id()
            ),
        ),
        (
            "close with an unknown source",
            format!(
                "INSERT INTO finance.account_period_closes
                   (id, company_id, account_id, month, closed_by, closed_at, system_balance,
                    compared_balance, compared_source, matched_lines)
                 VALUES (gen_random_uuid(), '{company}', '{}', '2026-07-01', gen_random_uuid(), now(), 0, 0, 'guess', 0)",
                pg.account.id()
            ),
        ),
        (
            "close of an account of another company",
            format!(
                "INSERT INTO finance.account_period_closes
                   (id, company_id, account_id, month, closed_by, closed_at, system_balance,
                    compared_balance, compared_source, matched_lines)
                 VALUES (gen_random_uuid(), gen_random_uuid(), '{}', '2026-07-01', gen_random_uuid(), now(), 0, 0, 'counted', 0)",
                pg.account.id()
            ),
        ),
        (
            "half-filled reopen fields",
            format!(
                "INSERT INTO finance.account_period_closes
                   (id, company_id, account_id, month, closed_by, closed_at, system_balance,
                    compared_balance, compared_source, matched_lines, reopened_by)
                 VALUES (gen_random_uuid(), '{company}', '{}', '2026-07-01', gen_random_uuid(), now(), 0, 0, 'counted', 0, gen_random_uuid())",
                pg.account.id()
            ),
        ),
        (
            "reopen reason of 9 characters",
            format!(
                "INSERT INTO finance.account_period_closes
                   (id, company_id, account_id, month, closed_by, closed_at, system_balance,
                    compared_balance, compared_source, matched_lines, reopened_by, reopened_at,
                    reopen_reason, reopen_cause)
                 VALUES (gen_random_uuid(), '{company}', '{}', '2026-07-01', gen_random_uuid(), now(), 0, 0, 'counted', 0,
                         gen_random_uuid(), now(), '123456789', 'account')",
                pg.account.id()
            ),
        ),
        (
            "close settings with a month that is not the 1st",
            format!(
                "INSERT INTO finance.account_close_settings
                   (account_id, company_id, statement_mode, first_close_month, updated_by, updated_at)
                 VALUES ('{}', '{company}', 'with_statement', '2026-07-15', gen_random_uuid(), now())",
                pg.account.id()
            ),
        ),
        (
            "close settings with an unknown mode",
            format!(
                "INSERT INTO finance.account_close_settings
                   (account_id, company_id, statement_mode, updated_by, updated_at)
                 VALUES ('{}', '{company}', 'both', gen_random_uuid(), now())",
                pg.account.id()
            ),
        ),
    ];
    for (what, sql) in attempts {
        let refused = sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&pool)
            .await
            .err()
            .and_then(|error| {
                error
                    .as_database_error()
                    .and_then(|database| database.code().map(|code| code.into_owned()))
            });
        assert!(
            matches!(refused.as_deref(), Some("23514" | "23503" | "23505")),
            "{what}: {refused:?}"
        );
    }
    assert_eq!(pg.stored().await, statement);
}

#[sqlx::test(migrations = false)]
async fn a_row_lock_timeout_answers_the_contention_conflict(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let options = (*pool.connect_options())
        .clone()
        .options([("lock_timeout", "200ms")]);
    let impatient = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.accounts WHERE id = $1 FOR UPDATE")
        .bind(pg.account.id())
        .execute(&mut *holder)
        .await
        .unwrap();
    let statement = pg.statement(SAMPLE);
    let refused = PgBankStatementRepository::new(impatient)
        .create(&statement, SAMPLE, &action(statement.id()))
        .await;
    match refused {
        Err(RepositoryError::Conflict(code)) => assert_eq!(code, shared_kernel::CONTENTION),
        other => panic!("expected the contention conflict, got {other:?}"),
    }
    holder.rollback().await.unwrap();
    assert_eq!(pg.count("bank_statements").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_statement_or_match_must_name_an_account_of_its_company(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let file_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.bank_statement_files (id, company_id, content, sha256, size_bytes)
         VALUES ($1, $2, 'x'::bytea, decode(repeat('00', 32), 'hex'), 1)",
    )
    .bind(file_id)
    .bind(pg.company_id)
    .execute(&pool)
    .await
    .unwrap();
    let foreign = |account_id: Uuid, company_id: Uuid| {
        sqlx::query(
            "INSERT INTO finance.bank_statements
               (id, company_id, account_id, month, format, file_id, period_start, period_end,
                line_count_file, uploaded_by, uploaded_at, retain_until)
             VALUES (gen_random_uuid(), $1, $2, '2026-07-01', 'ofx', $3, '2026-07-01',
                     '2026-07-31', 0, gen_random_uuid(), now(), '2031-12-31')",
        )
        .bind(company_id)
        .bind(account_id)
        .bind(file_id)
    };
    let missing = foreign(Uuid::now_v7(), pg.company_id)
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(
        missing
            .as_database_error()
            .unwrap()
            .is_foreign_key_violation()
    );
    let statement = pg.statement(SAMPLE);
    pg.repository
        .create(&statement, SAMPLE, &action(statement.id()))
        .await
        .unwrap();
    let other_company = sqlx::query(
        "INSERT INTO finance.statement_matches
           (id, company_id, statement_id, account_id, month, created_by, created_at)
         VALUES (gen_random_uuid(), $1, $2, $3, '2026-07-01', gen_random_uuid(), now())",
    )
    .bind(pg.company_id)
    .bind(statement.id())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(
        other_company
            .as_database_error()
            .unwrap()
            .is_foreign_key_violation()
    );
}

mod reconciliation {
    use super::*;
    use crate::enterprise::entities::category::Category;
    use crate::enterprise::entities::transaction::{
        Transaction, TransactionCorrection, TransactionDraft,
    };
    use crate::enterprise::value_objects::cash_direction::CashDirection;
    use crate::enterprise::value_objects::category_kind::CategoryKind;
    use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

    struct Ledger {
        pg: Pg,
        category: Category,
        statement: BankStatement,
    }

    impl Ledger {
        async fn new(pool: &PgPool) -> Self {
            let pg = Pg::new(pool).await;
            let category = Category::new(pg.company_id, "Tarifas", CategoryKind::Expense).unwrap();
            let mut changes = Changes::audited(action(category.id()));
            changes.categories.push(Stored::New(category.clone()));
            assert!(pg.unit_of_work().commit(changes).await.unwrap());
            let bytes = file(&[("B1", "20260710", "100.00")]);
            let statement = pg.statement(&bytes);
            pg.repository
                .create(&statement, &bytes, &action(statement.id()))
                .await
                .unwrap();
            Self {
                pg,
                category,
                statement,
            }
        }

        fn line(&self, fitid: &str) -> Pick {
            let line = self
                .statement
                .lines()
                .iter()
                .find(|line| line.fitid == fitid)
                .unwrap();
            Pick {
                id: line.id,
                amount: line.amount,
            }
        }

        async fn transaction(
            &self,
            direction: CashDirection,
            amount: i64,
            on: &str,
        ) -> Transaction {
            let transaction = Transaction::new(TransactionDraft {
                company_id: self.pg.company_id,
                account_id: self.pg.account.id(),
                direction,
                amount,
                occurred_on: date(on),
                description: "Tarifa",
                origin: TransactionOrigin::Manual(self.category.id()),
            })
            .unwrap();
            let mut changes = Changes::audited(action(transaction.id()));
            changes.transactions.push(Stored::New(transaction.clone()));
            assert!(self.pg.unit_of_work().commit(changes).await.unwrap());
            transaction
        }

        async fn change(&self, transaction: Transaction) {
            let mut changes = Changes::audited(action(transaction.id()));
            changes.transactions.push(Stored::Changed(transaction));
            assert!(self.pg.unit_of_work().commit(changes).await.unwrap());
        }

        fn corrected(
            &self,
            transaction: &Transaction,
            amount: i64,
            on: &str,
            text: &str,
        ) -> Transaction {
            let mut corrected = transaction.clone();
            corrected
                .correct(TransactionCorrection {
                    account_id: transaction.account_id(),
                    amount,
                    occurred_on: date(on),
                    description: text,
                    category_id: self.category.id(),
                    planting_id: None,
                })
                .unwrap();
            corrected
        }

        async fn matched(&self, lines: &[Pick], transactions: &[&Transaction]) -> Uuid {
            let new = NewMatch {
                id: Uuid::now_v7(),
                created_by: Uuid::now_v7(),
                created_at: shared_kernel::now(),
                lines: lines.to_vec(),
                transactions: transactions
                    .iter()
                    .map(|transaction| Pick {
                        id: transaction.id(),
                        amount: transaction.signed_amount(),
                    })
                    .collect(),
            };
            let write = self
                .pg
                .repository
                .create_match(&self.statement, &new, &action(new.id))
                .await
                .unwrap();
            assert_eq!(write, StatementWrite::Done(MatchWrite::Written));
            new.id
        }

        async fn excluded(&self, line: Pick, transaction: &Transaction) {
            let write = self
                .pg
                .repository
                .exclude(
                    &self.statement,
                    &NewExclusion {
                        line,
                        transaction: Pick {
                            id: transaction.id(),
                            amount: transaction.signed_amount(),
                        },
                        created_by: Uuid::now_v7(),
                        created_at: shared_kernel::now(),
                    },
                    &action(line.id),
                )
                .await
                .unwrap();
            assert_eq!(write, StatementWrite::Done(MatchWrite::Written));
        }

        async fn matches(&self) -> Vec<ManualMatch> {
            self.pg
                .repository
                .manual_matches(self.pg.company_id, self.statement.id())
                .await
                .unwrap()
        }

        async fn exclusions(&self) -> Vec<Exclusion> {
            self.pg
                .repository
                .exclusions(self.pg.company_id, self.statement.id())
                .await
                .unwrap()
        }
    }

    async fn audits(pool: &PgPool) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    impl Pg {
        fn unit_of_work(
            &self,
        ) -> std::sync::Arc<dyn crate::application::repositories::traits::unit_of_work::UnitOfWork>
        {
            repositories(&self.pool).unit_of_work
        }
    }

    #[sqlx::test(migrations = false)]
    async fn reads_the_live_transactions_of_the_account_in_the_month_signed(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let fee = ledger
            .transaction(CashDirection::Out, 4_700, "2026-07-27")
            .await;
        let deposit = ledger
            .transaction(CashDirection::In, 10_000, "2026-07-01")
            .await;
        ledger.transaction(CashDirection::In, 1, "2026-08-01").await;
        let mut removed = ledger.transaction(CashDirection::In, 2, "2026-07-02").await;
        removed.remove();
        ledger.change(removed).await;

        let side = ledger
            .pg
            .repository
            .system_side(
                ledger.pg.company_id,
                ledger.pg.account.id(),
                date("2026-07-01"),
                10,
            )
            .await
            .unwrap();

        let ids: Vec<(Uuid, i64)> = side.iter().map(|entry| (entry.id, entry.amount)).collect();
        assert_eq!(ids, vec![(deposit.id(), 10_000), (fee.id(), -4_700)]);
        assert_eq!(side[0].origin, SystemOrigin::Manual);
        assert_eq!(side[0].category_name.as_deref(), Some("Tarifas"));
        let limited = ledger
            .pg
            .repository
            .system_side(
                ledger.pg.company_id,
                ledger.pg.account.id(),
                date("2026-07-01"),
                1,
            )
            .await
            .unwrap();
        assert_eq!(limited.len(), 1);
        let foreign = ledger
            .pg
            .repository
            .system_side(
                Uuid::now_v7(),
                ledger.pg.account.id(),
                date("2026-07-01"),
                10,
            )
            .await
            .unwrap();
        assert!(foreign.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn the_system_balance_is_the_opening_plus_live_transactions_to_the_day(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        ledger
            .transaction(CashDirection::In, 10_000, "2026-06-30")
            .await;
        ledger
            .transaction(CashDirection::Out, 4_700, "2026-07-31")
            .await;
        ledger
            .transaction(CashDirection::Out, 1_000, "2026-08-01")
            .await;
        let balance = ledger
            .pg
            .repository
            .system_balance(
                ledger.pg.company_id,
                ledger.pg.account.id(),
                date("2026-07-31"),
            )
            .await
            .unwrap();
        assert_eq!(balance, 5_300);
    }

    #[sqlx::test(migrations = false)]
    async fn stores_a_manual_match_with_its_audit_and_reads_it_back(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let fee = ledger
            .transaction(CashDirection::Out, 3_000, "2026-07-27")
            .await;
        let rest = ledger
            .transaction(CashDirection::Out, 2_200, "2026-07-27")
            .await;
        let line = ledger.line("90000000017");

        let match_id = ledger.matched(&[line], &[&fee, &rest]).await;

        let found = ledger.matches().await;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, match_id);
        assert_eq!(found[0].line_ids, vec![line.id]);
        let mut expected = vec![fee.id(), rest.id()];
        expected.sort();
        assert_eq!(found[0].transaction_ids, expected);
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'entity_id' = $1",
        )
        .bind(match_id.to_string())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(audits, 1);
        let foreign = ledger
            .pg
            .repository
            .manual_matches(Uuid::now_v7(), ledger.statement.id())
            .await
            .unwrap();
        assert!(foreign.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_line_or_transaction_already_matched_writes_nothing(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let fee = ledger
            .transaction(CashDirection::Out, 4_700, "2026-07-27")
            .await;
        ledger.matched(&[ledger.line("90000000017")], &[&fee]).await;
        let again = NewMatch {
            id: Uuid::now_v7(),
            created_by: Uuid::now_v7(),
            created_at: shared_kernel::now(),
            lines: vec![ledger.line("90000000017")],
            transactions: vec![Pick {
                id: fee.id(),
                amount: -4_700,
            }],
        };
        let write = ledger
            .pg
            .repository
            .create_match(&ledger.statement, &again, &action(again.id))
            .await
            .unwrap();
        assert_eq!(write, StatementWrite::Done(MatchWrite::AlreadyMatched));
        assert_eq!(ledger.pg.count("statement_matches").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_match_on_a_changed_amount_or_a_foreign_transaction_conflicts(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let fee = ledger
            .transaction(CashDirection::Out, 5_000, "2026-07-27")
            .await;
        for transaction in [
            Pick {
                id: fee.id(),
                amount: -4_700,
            },
            Pick {
                id: Uuid::now_v7(),
                amount: -4_700,
            },
        ] {
            let new = NewMatch {
                id: Uuid::now_v7(),
                created_by: Uuid::now_v7(),
                created_at: shared_kernel::now(),
                lines: vec![ledger.line("90000000017")],
                transactions: vec![transaction],
            };
            let refused = ledger
                .pg
                .repository
                .create_match(&ledger.statement, &new, &action(new.id))
                .await;
            assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
        }
        assert_eq!(ledger.pg.count("statement_matches").await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn match_undo_and_exclusion_refuse_a_closed_period_writing_nothing(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let fee = ledger
            .transaction(CashDirection::Out, 4_700, "2026-07-27")
            .await;
        let match_id = ledger.matched(&[ledger.line("90000000017")], &[&fee]).await;
        ledger.pg.close("2026-08-01").await;
        let outbox = audits(&pool).await;

        let removed = ledger
            .pg
            .repository
            .remove_match(
                &ledger.statement,
                match_id,
                Uuid::now_v7(),
                shared_kernel::now(),
                &action(match_id),
            )
            .await
            .unwrap();
        let excluded = ledger
            .pg
            .repository
            .exclude(
                &ledger.statement,
                &NewExclusion {
                    line: ledger.line("B1"),
                    transaction: Pick {
                        id: fee.id(),
                        amount: -4_700,
                    },
                    created_by: Uuid::now_v7(),
                    created_at: shared_kernel::now(),
                },
                &action(match_id),
            )
            .await
            .unwrap();
        let new = NewMatch {
            id: Uuid::now_v7(),
            created_by: Uuid::now_v7(),
            created_at: shared_kernel::now(),
            lines: vec![ledger.line("B1")],
            transactions: vec![],
        };
        let created = ledger
            .pg
            .repository
            .create_match(&ledger.statement, &new, &action(new.id))
            .await
            .unwrap();

        assert_eq!(removed, StatementWrite::PeriodClosed);
        assert_eq!(excluded, StatementWrite::PeriodClosed);
        assert_eq!(created, StatementWrite::PeriodClosed);
        assert_eq!(ledger.pg.count("statement_matches").await, 1);
        assert_eq!(ledger.pg.count("statement_auto_exclusions").await, 0);
        assert_eq!(audits(&pool).await, outbox);
    }

    #[sqlx::test(migrations = false)]
    async fn undoes_a_manual_match_and_its_rows_and_keeps_every_pair_apart(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let line = ledger.line("90000000017");
        let fee = ledger
            .transaction(CashDirection::Out, 3_000, "2026-07-27")
            .await;
        let rest = ledger
            .transaction(CashDirection::Out, 1_700, "2026-07-27")
            .await;
        ledger.excluded(line, &rest).await;
        let match_id = ledger.matched(&[line], &[&fee, &rest]).await;

        let removed = ledger
            .pg
            .repository
            .remove_match(
                &ledger.statement,
                match_id,
                Uuid::now_v7(),
                shared_kernel::now(),
                &action(match_id),
            )
            .await
            .unwrap();
        let unknown = ledger
            .pg
            .repository
            .remove_match(
                &ledger.statement,
                Uuid::now_v7(),
                Uuid::now_v7(),
                shared_kernel::now(),
                &action(match_id),
            )
            .await
            .unwrap();

        assert_eq!(removed, StatementWrite::Done(true));
        assert_eq!(unknown, StatementWrite::Done(false));
        assert_eq!(ledger.pg.count("statement_matches").await, 0);
        assert_eq!(ledger.pg.count("statement_match_lines").await, 0);
        assert_eq!(ledger.pg.count("statement_match_transactions").await, 0);
        let apart = ledger.exclusions().await;
        assert_eq!(apart.len(), 2);
        for transaction in [&fee, &rest] {
            assert!(apart.contains(&Exclusion {
                line_id: line.id,
                transaction_id: transaction.id()
            }));
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_posted_line_saves_its_entry_and_its_match_or_neither(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let line = ledger.line("90000000017");
        let posted = |picked: Pick| {
            let transaction = Transaction::new(TransactionDraft {
                company_id: ledger.pg.company_id,
                account_id: ledger.pg.account.id(),
                direction: CashDirection::Out,
                amount: 4_700,
                occurred_on: date("2026-07-27"),
                description: "Tarifa",
                origin: TransactionOrigin::Manual(ledger.category.id()),
            })
            .unwrap();
            let mut changes = Changes::audited(action(transaction.id()));
            changes.statement_match = Some((
                ledger.statement.clone(),
                NewMatch {
                    id: Uuid::now_v7(),
                    created_by: Uuid::now_v7(),
                    created_at: shared_kernel::now(),
                    lines: vec![picked],
                    transactions: vec![Pick {
                        id: transaction.id(),
                        amount: transaction.signed_amount(),
                    }],
                },
            ));
            changes.transactions.push(Stored::New(transaction));
            changes
        };

        assert!(ledger.pg.unit_of_work().commit(posted(line)).await.unwrap());
        assert_eq!(ledger.matches().await[0].line_ids, vec![line.id]);
        assert_eq!(ledger.pg.count("transactions").await, 1);
        let outbox = audits(&pool).await;

        for (picked, name) in [
            (line, STATEMENT_LINE_MATCHED),
            (
                Pick {
                    id: Uuid::now_v7(),
                    amount: -4_700,
                },
                STATEMENT_LINE_GONE,
            ),
            (
                Pick {
                    amount: 4_700,
                    ..ledger.line("B1")
                },
                STATEMENT_LINE_GONE,
            ),
        ] {
            let refused = ledger.pg.unit_of_work().commit(posted(picked)).await;
            assert!(
                matches!(&refused, Err(RepositoryError::Conflict(found)) if found == name),
                "{refused:?}"
            );
        }
        assert_eq!(ledger.pg.count("transactions").await, 1);
        assert_eq!(ledger.pg.count("statement_matches").await, 1);
        assert_eq!(audits(&pool).await, outbox);
    }

    #[sqlx::test(migrations = false)]
    async fn stores_an_exclusion_once(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let fee = ledger
            .transaction(CashDirection::Out, 4_700, "2026-07-27")
            .await;
        let line = ledger.line("90000000017");
        ledger.excluded(line, &fee).await;
        let again = ledger
            .pg
            .repository
            .exclude(
                &ledger.statement,
                &NewExclusion {
                    line,
                    transaction: Pick {
                        id: fee.id(),
                        amount: -4_700,
                    },
                    created_by: Uuid::now_v7(),
                    created_at: shared_kernel::now(),
                },
                &action(line.id),
            )
            .await
            .unwrap();
        assert_eq!(again, StatementWrite::Done(MatchWrite::AlreadyMatched));
        assert_eq!(
            ledger.exclusions().await,
            vec![Exclusion {
                line_id: line.id,
                transaction_id: fee.id()
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn reads_the_first_month_and_the_closes_from_the_month_before(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        sqlx::query(
            "INSERT INTO finance.account_close_settings
               (account_id, company_id, statement_mode, first_close_month, updated_by, updated_at)
             VALUES ($1, $2, 'with_statement', '2026-06-01', $3, now())",
        )
        .bind(ledger.pg.account.id())
        .bind(ledger.pg.company_id)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        ledger.pg.close("2026-05-01").await;
        let june = ledger.pg.close("2026-06-01").await;
        let july = ledger.pg.close("2026-07-01").await;

        let record = ledger
            .pg
            .repository
            .period_record(
                ledger.pg.company_id,
                ledger.pg.account.id(),
                date("2026-07-01"),
            )
            .await
            .unwrap();

        assert_eq!(record.first_close_month, Some(date("2026-06-01")));
        let ids: Vec<Uuid> = record.closes.iter().map(|close| close.id).collect();
        assert_eq!(ids, vec![june, july]);
        assert!(record.closes.iter().all(|close| !close.reopened));
    }

    #[sqlx::test(migrations = false)]
    async fn a_corrected_amount_date_or_account_drops_its_match_and_exclusions(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let fee = ledger
            .transaction(CashDirection::Out, 4_700, "2026-07-27")
            .await;
        let other = ledger
            .transaction(CashDirection::In, 10_000, "2026-07-10")
            .await;
        ledger.matched(&[ledger.line("90000000017")], &[&fee]).await;
        ledger.excluded(ledger.line("B1"), &fee).await;
        let kept = ledger.matched(&[ledger.line("B1")], &[&other]).await;

        ledger
            .change(ledger.corrected(&fee, 5_000, "2026-07-27", "Tarifa"))
            .await;

        let found = ledger.matches().await;
        assert_eq!(
            found.iter().map(|found| found.id).collect::<Vec<_>>(),
            vec![kept]
        );
        assert!(ledger.exclusions().await.is_empty());
        assert_eq!(ledger.pg.count("statement_match_transactions").await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_moved_date_drops_the_whole_group_match(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let first = ledger
            .transaction(CashDirection::Out, 3_000, "2026-07-27")
            .await;
        let second = ledger
            .transaction(CashDirection::Out, 2_200, "2026-07-27")
            .await;
        ledger
            .matched(&[ledger.line("90000000017")], &[&first, &second])
            .await;

        ledger
            .change(ledger.corrected(&first, 3_000, "2026-07-26", "Tarifa"))
            .await;

        assert!(ledger.matches().await.is_empty());
        assert_eq!(ledger.pg.count("statement_match_lines").await, 0);
        assert_eq!(ledger.pg.count("statement_match_transactions").await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_transaction_drops_its_match(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let mut fee = ledger
            .transaction(CashDirection::Out, 4_700, "2026-07-27")
            .await;
        ledger.matched(&[ledger.line("90000000017")], &[&fee]).await;
        fee.remove();
        ledger.change(fee).await;
        assert!(ledger.matches().await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_description_change_keeps_the_match(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let fee = ledger
            .transaction(CashDirection::Out, 4_700, "2026-07-27")
            .await;
        let match_id = ledger.matched(&[ledger.line("90000000017")], &[&fee]).await;
        ledger.excluded(ledger.line("B1"), &fee).await;
        ledger
            .change(ledger.corrected(&fee, 4_700, "2026-07-27", "Tarifa do pacote"))
            .await;
        assert_eq!(ledger.matches().await[0].id, match_id);
        assert_eq!(ledger.exclusions().await.len(), 1);
    }

    async fn wait_until_blocked(pool: &PgPool) {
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
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("the write did not wait for the lock");
    }

    #[sqlx::test(migrations = false)]
    async fn a_change_waits_for_a_match_in_flight_and_then_drops_it(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let fee = ledger
            .transaction(CashDirection::Out, 4_700, "2026-07-27")
            .await;
        let line = ledger.line("90000000017");
        let mut holder = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM finance.transactions WHERE id = $1 FOR SHARE")
            .bind(fee.id())
            .execute(&mut *holder)
            .await
            .unwrap();
        let corrected = ledger.corrected(&fee, 5_000, "2026-07-27", "Tarifa");
        let unit_of_work = ledger.pg.unit_of_work();
        let change = tokio::spawn(async move {
            let mut changes = Changes::audited(action(corrected.id()));
            changes.transactions.push(Stored::Changed(corrected));
            unit_of_work.commit(changes).await
        });
        wait_until_blocked(&pool).await;
        let match_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.statement_matches
               (id, company_id, statement_id, account_id, month, created_by, created_at)
             VALUES ($1, $2, $3, $4, '2026-07-01', $5, now())",
        )
        .bind(match_id)
        .bind(ledger.pg.company_id)
        .bind(ledger.statement.id())
        .bind(ledger.pg.account.id())
        .bind(Uuid::now_v7())
        .execute(&mut *holder)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.statement_match_lines (match_id, line_id, company_id)
             VALUES ($1, $2, $3)",
        )
        .bind(match_id)
        .bind(line.id)
        .bind(ledger.pg.company_id)
        .execute(&mut *holder)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.statement_match_transactions (match_id, transaction_id, company_id)
             VALUES ($1, $2, $3)",
        )
        .bind(match_id)
        .bind(fee.id())
        .bind(ledger.pg.company_id)
        .execute(&mut *holder)
        .await
        .unwrap();
        holder.commit().await.unwrap();
        assert!(change.await.unwrap().unwrap());
        assert!(ledger.matches().await.is_empty());
        assert_eq!(ledger.pg.count("statement_match_transactions").await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_match_waits_for_a_change_in_flight_and_then_conflicts(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let fee = ledger
            .transaction(CashDirection::Out, 4_700, "2026-07-27")
            .await;
        let line = ledger.line("90000000017");
        let mut holder = pool.begin().await.unwrap();
        sqlx::query("UPDATE finance.transactions SET amount = 5000 WHERE id = $1")
            .bind(fee.id())
            .execute(&mut *holder)
            .await
            .unwrap();
        let repository = PgBankStatementRepository::new(pool.clone());
        let statement = ledger.statement.clone();
        let new = NewMatch {
            id: Uuid::now_v7(),
            created_by: Uuid::now_v7(),
            created_at: shared_kernel::now(),
            lines: vec![line],
            transactions: vec![Pick {
                id: fee.id(),
                amount: fee.signed_amount(),
            }],
        };
        let write = tokio::spawn(async move {
            repository
                .create_match(&statement, &new, &action(new.id))
                .await
        });
        wait_until_blocked(&pool).await;
        holder.commit().await.unwrap();
        assert!(matches!(
            write.await.unwrap(),
            Err(RepositoryError::Conflict(_))
        ));
        assert!(ledger.matches().await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn the_system_side_ignores_other_accounts_removed_rows_and_other_months(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let kept = ledger
            .transaction(CashDirection::Out, 100, "2026-07-31")
            .await;
        ledger
            .transaction(CashDirection::Out, 200, "2026-08-01")
            .await;
        ledger
            .transaction(CashDirection::Out, 300, "2026-06-30")
            .await;
        let mut removed = ledger
            .transaction(CashDirection::Out, 400, "2026-07-15")
            .await;
        removed.remove();
        ledger.change(removed).await;
        let entries = ledger
            .pg
            .repository
            .system_side(
                ledger.pg.company_id,
                ledger.pg.account.id(),
                date("2026-07-01"),
                10,
            )
            .await
            .unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, kept.id());
        assert_eq!(entries[0].amount, -100);
        let other = ledger
            .pg
            .repository
            .system_side(
                Uuid::now_v7(),
                ledger.pg.account.id(),
                date("2026-07-01"),
                10,
            )
            .await
            .unwrap();
        assert!(other.is_empty());
        let limited = ledger
            .pg
            .repository
            .system_side(
                ledger.pg.company_id,
                ledger.pg.account.id(),
                date("2026-07-01"),
                0,
            )
            .await
            .unwrap();
        assert!(limited.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_direction_differing_from_the_stored_row_drops_the_match(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let fee = ledger
            .transaction(CashDirection::Out, 4_700, "2026-07-27")
            .await;
        ledger.matched(&[ledger.line("90000000017")], &[&fee]).await;
        sqlx::query("UPDATE finance.transactions SET direction = 'in' WHERE id = $1")
            .bind(fee.id())
            .execute(&pool)
            .await
            .unwrap();
        ledger
            .change(ledger.corrected(&fee, 4_700, "2026-07-27", "Tarifa do pacote"))
            .await;
        assert!(ledger.matches().await.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_transfer_row_names_the_other_side_account_even_removed(pool: PgPool) {
        let ledger = Ledger::new(&pool).await;
        let other = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.accounts
               (id, company_id, name, kind, opening_balance, opening_on, created_at, deleted_at)
             VALUES ($1, $2, 'Caixa antigo', 'cash', 0, '2026-01-01', now(), now())",
        )
        .bind(other)
        .bind(ledger.pg.company_id)
        .execute(&pool)
        .await
        .unwrap();
        let transfer_id = Uuid::now_v7();
        for (account_id, direction) in [(ledger.pg.account.id(), "in"), (other, "out")] {
            sqlx::query(
                "INSERT INTO finance.transactions
                   (id, company_id, account_id, direction, amount, occurred_on, description,
                    origin, origin_id, created_at)
                 VALUES ($1, $2, $3, $4, 900, '2026-07-03', 'Transferência', 'transfer', $5, now())",
            )
            .bind(Uuid::now_v7())
            .bind(ledger.pg.company_id)
            .bind(account_id)
            .bind(direction)
            .bind(transfer_id)
            .execute(&pool)
            .await
            .unwrap();
        }
        let fee = ledger
            .transaction(CashDirection::Out, 4_700, "2026-07-27")
            .await;

        let side = ledger
            .pg
            .repository
            .system_side(
                ledger.pg.company_id,
                ledger.pg.account.id(),
                date("2026-07-01"),
                10,
            )
            .await
            .unwrap();

        let transfer = side
            .iter()
            .find(|entry| entry.origin == SystemOrigin::Transfer)
            .unwrap();
        assert_eq!(transfer.counterpart_account_id, Some(other));
        assert_eq!(
            transfer.counterpart_account_name.as_deref(),
            Some("Caixa antigo")
        );
        let manual = side.iter().find(|entry| entry.id == fee.id()).unwrap();
        assert_eq!(manual.counterpart_account_id, None);
    }
}

#[sqlx::test(migrations = false)]
async fn find_header_reads_the_statement_without_its_lines_and_scoped_to_the_company(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let bytes = file(&[("F2", "20260728", "-10.00"), ("F3", "20260729", "-20.00")]);
    let statement = pg.statement(&bytes);
    pg.repository
        .create(&statement, &bytes, &action(statement.id()))
        .await
        .unwrap();

    let header = pg
        .repository
        .find_header(pg.company_id, pg.account.id(), date("2026-07-01"))
        .await
        .unwrap()
        .unwrap();
    let full = pg.stored().await;

    assert!(header.lines().is_empty());
    assert_eq!(full.lines().len(), 3);
    assert_eq!(header.id(), full.id());
    assert_eq!(header.file_id(), full.file_id());
    assert_eq!(header.month(), full.month());
    assert_eq!(header.compared_balance(), full.compared_balance());
    assert_eq!(header.uploaded_by(), full.uploaded_by());
    assert_eq!(header.uploaded_at(), full.uploaded_at());
    assert!(
        pg.repository
            .find_header(Uuid::now_v7(), pg.account.id(), date("2026-07-01"))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        pg.repository
            .find_header(pg.company_id, pg.account.id(), date("2026-08-01"))
            .await
            .unwrap()
            .is_none()
    );
}
