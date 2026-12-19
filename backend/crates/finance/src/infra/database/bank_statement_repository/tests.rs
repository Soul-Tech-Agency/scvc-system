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
const TRANSACTION: &str = "<STMTTRN>\n<TRNTYPE>DEBIT</TRNTYPE>\n<DTPOSTED>20260727000000[-3:GMT]</DTPOSTED>\n<TRNAMT>-52.00</TRNAMT>\n<FITID>22948916623</FITID>\n<REFNUM>22948916623</REFNUM>\n<MEMO>CESTA DE RELACIONAMENTO-          </MEMO>\n</STMTTRN>\n";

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
                .replace("22948916623", fitid)
                .replace("20260727", posted)
                .replace("-52.00", amount)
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
    let kept = pg.add_match(&first, &["22948916623"]).await;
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
        .find(|l| l.fitid == "22948916623")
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
