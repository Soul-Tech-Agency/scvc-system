use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{TimeDelta, Utc};
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use staff::{CompanyDirectory, DirectoryCompany};
use uuid::Uuid;

use super::{
    Job, Outcome, awaiting_alerts, certificate_expiry, employee_terminations, run_once,
    salary_launch,
};
use crate::adapters::PartyCompanyDirectory;

const CONNECTION_LOST: &str = "57P01";
const BROKEN_ROW: &str = "P0001";

async fn migrated(pool: &PgPool) -> [Uuid; 2] {
    party::migrate(pool).await.unwrap();
    staff::migrate(pool).await.unwrap();
    finance::migrate(pool).await.unwrap();
    fiscal::migrate(pool).await.unwrap();
    [
        company(pool, "11222333000181").await,
        company(pool, "11444777000161").await,
    ]
}

async fn company(pool: &PgPool, document: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.companies (id, name, document, kind, version, created_at)
         VALUES ($1, 'Cerealista Boa Safra', $2, 'grain_merchant', 1, now())",
    )
    .bind(id)
    .bind(document)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn employee(pool: &PgPool, company_id: Uuid, terminated_on: Option<&str>) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO staff.employees
           (id, company_id, partner_id, kind, job_title, admitted_on, terminated_on, version,
            created_at)
         VALUES ($1, $2, $3, 'registered', 'Operador', '2025-01-01', $4::date, 1, now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(Uuid::now_v7())
    .bind(terminated_on)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn salary(pool: &PgPool, company_id: Uuid) {
    let employee_id = employee(pool, company_id, None).await;
    sqlx::query(
        "INSERT INTO staff.employee_salaries
           (employee_id, company_id, amount, due_rule, category_id, starts_month, updated_at)
         VALUES ($1, $2, 250000, 'fifth_business_day', $3, date_trunc('month', now())::date,
                 now())",
    )
    .bind(employee_id)
    .bind(company_id)
    .bind(Uuid::now_v7())
    .execute(pool)
    .await
    .unwrap();
}

async fn certificate(pool: &PgPool, company_id: Uuid) {
    sqlx::query(
        "INSERT INTO fiscal.profiles
           (company_id, legal_name, state_registration, tax_regime, street, number, district,
            city, city_code, state, zip, updated_at)
         VALUES ($1, 'Cerealista Boa Safra Ltda', '1234567890', 'normal', 'Rua A', '1', 'Centro',
                 'Londrina', '4113700', 'PR', '86010000', now())",
    )
    .bind(company_id)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO fiscal.certificates (company_id, pfx, password, owner, expires_at)
         VALUES ($1, 'x', 'x', 'Cerealista Boa Safra', $2)",
    )
    .bind(company_id)
    .bind(Utc::now() + TimeDelta::days(10))
    .execute(pool)
    .await
    .unwrap();
}

/// Every write of this company to the table fails with the code, until `heal`.
async fn break_writes(pool: &PgPool, table: &str, company_id: Uuid, code: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE OR REPLACE FUNCTION public.broken() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN RAISE EXCEPTION 'broken' USING ERRCODE = '{code}'; END $$;
         CREATE OR REPLACE TRIGGER broken BEFORE INSERT OR UPDATE ON {table} FOR EACH ROW
         WHEN (NEW.company_id = '{company_id}') EXECUTE FUNCTION public.broken();"
    )))
    .execute(pool)
    .await
    .unwrap();
}

async fn heal(pool: &PgPool, table: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DROP TRIGGER broken ON {table}"
    )))
    .execute(pool)
    .await
    .unwrap();
}

async fn sent(pool: &PgPool, event_type: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM outbox.events WHERE event_type = $1")
        .bind(event_type)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// One of two companies fails: the other goes on, the run says it did not finish, and the next one
/// does only what was left, once.
async fn one_company_fails_and_the_next_run_does_the_rest(
    pool: &PgPool,
    job: &Job,
    table: &str,
    failing: Uuid,
    event_type: &str,
) {
    for (code, outcome) in [
        (BROKEN_ROW, Outcome::Incomplete),
        (CONNECTION_LOST, Outcome::NoConnection),
    ] {
        break_writes(pool, table, failing, code).await;
        assert_eq!(run_once(pool, job).await, outcome);
    }
    let of_the_other = sent(pool, event_type).await;
    assert!(of_the_other > 0);
    heal(pool, table).await;

    assert!(matches!(run_once(pool, job).await, Outcome::Ran(count) if count > 0));
    assert_eq!(sent(pool, event_type).await, 2 * of_the_other);
    assert_eq!(run_once(pool, job).await, Outcome::Ran(0));
    assert_eq!(sent(pool, event_type).await, 2 * of_the_other);
}

#[sqlx::test]
async fn a_termination_left_undone_is_published_by_the_next_run_once(pool: PgPool) {
    let companies = migrated(&pool).await;
    for company_id in companies {
        employee(&pool, company_id, Some("2026-03-15")).await;
    }

    one_company_fails_and_the_next_run_does_the_rest(
        &pool,
        &employee_terminations::at_startup(),
        "staff.employees",
        companies[0],
        "EmployeeTerminated",
    )
    .await;
}

#[sqlx::test]
async fn a_salary_left_undone_is_launched_by_the_next_run_once(pool: PgPool) {
    let companies = migrated(&pool).await;
    for company_id in companies {
        salary(&pool, company_id).await;
    }
    let recorded = |action: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM outbox.events
                 WHERE event_type = 'ActionPerformed' AND ($1 = '' OR payload::text LIKE $1)",
            )
            .bind(action)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };

    one_company_fails_and_the_next_run_does_the_rest(
        &pool,
        &salary_launch::at_startup(),
        "staff.salary_launches",
        companies[0],
        "EmployeeSalaryLaunchRequested",
    )
    .await;

    let before = (recorded("").await, recorded("%salary_launch_run%").await);
    assert_eq!(before.1, 4);
    run_once(&pool, &salary_launch::at_startup()).await;
    let after = (recorded("").await, recorded("%salary_launch_run%").await);
    assert_eq!(after, (before.0 + 1, before.1 + 1));
}

#[sqlx::test]
async fn a_certificate_warning_left_undone_is_sent_by_the_next_run_once(pool: PgPool) {
    let companies = migrated(&pool).await;
    for company_id in companies {
        certificate(&pool, company_id).await;
    }

    one_company_fails_and_the_next_run_does_the_rest(
        &pool,
        &certificate_expiry::job(Utc::now()),
        "fiscal.certificates",
        companies[0],
        "CertificateExpiryDetected",
    )
    .await;
}

/// The company of a new ticket that waits for its links, whose held alert is due.
async fn awaiting_ticket(pool: &PgPool) -> Uuid {
    let (company_id, scale_id, ticket_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
         VALUES ('{scale_id}', '{company_id}', 'Balança 1', '{company_id}', now());
         INSERT INTO weighing.tickets
           (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
            gross_weight_kg, first_weighing_at, second_weighing_at, sent_fingerprint, created_at)
         VALUES ('{ticket_id}', '{company_id}', '{scale_id}', '1', '48213', 'inbound', 15000,
                 33000, now(), now(), 'f', now());
         INSERT INTO weighing.ticket_stock (ticket_id, stock_status)
         VALUES ('{ticket_id}', 'awaiting_links');
         INSERT INTO weighing.ticket_alerts
           (ticket_id, company_id, scale_id, status, reason, due_at, created_at)
         VALUES ('{ticket_id}', '{company_id}', '{scale_id}', 'held', 'ceiling',
                 now() - interval '1 minute', now() - interval '2 hours');"
    )))
    .execute(pool)
    .await
    .unwrap();
    company_id
}

/// The companies whose alert still waits for a run. At night a run puts the alert off until the
/// morning instead of sending it, and that takes it out of here too.
async fn due_alerts(pool: &PgPool) -> Vec<Uuid> {
    sqlx::query_scalar(
        "SELECT company_id FROM weighing.ticket_alerts
         WHERE status = 'held' AND due_at <= now() ORDER BY due_at",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn move_alert(pool: &PgPool, company_id: Uuid, scale_id: Uuid) {
    sqlx::query("UPDATE weighing.ticket_alerts SET scale_id = $2 WHERE company_id = $1")
        .bind(company_id)
        .bind(scale_id)
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test]
async fn a_scale_whose_awaiting_alerts_fail_does_not_hold_the_others(pool: PgPool) {
    weighing::migrate(&pool).await.unwrap();
    let job = awaiting_alerts::job();
    let messages = || sent(&pool, "TicketsAwaitingLinkSummarized");
    let failing = awaiting_ticket(&pool).await;
    let scale_id: Uuid =
        sqlx::query_scalar("SELECT scale_id FROM weighing.ticket_alerts WHERE company_id = $1")
            .bind(failing)
            .fetch_one(&pool)
            .await
            .unwrap();

    let other = awaiting_ticket(&pool).await;
    assert_eq!(due_alerts(&pool).await, [failing, other]);
    move_alert(&pool, failing, Uuid::now_v7()).await;
    assert_eq!(run_once(&pool, &job).await, Outcome::Incomplete);
    assert_eq!(due_alerts(&pool).await, [failing]);
    move_alert(&pool, failing, scale_id).await;

    for (code, outcome) in [
        (BROKEN_ROW, Outcome::Incomplete),
        (CONNECTION_LOST, Outcome::NoConnection),
    ] {
        let other = awaiting_ticket(&pool).await;
        assert_eq!(due_alerts(&pool).await, [failing, other]);
        break_writes(&pool, "weighing.ticket_alerts", failing, code).await;
        assert_eq!(run_once(&pool, &job).await, outcome);
        assert_eq!(due_alerts(&pool).await, [failing]);
        heal(&pool, "weighing.ticket_alerts").await;
    }
    let of_the_others = messages().await;

    assert!(matches!(run_once(&pool, &job).await, Outcome::Ran(_)));
    assert!(due_alerts(&pool).await.is_empty());
    let of_all = messages().await;
    assert!(of_all >= of_the_others && of_all <= 4);
    assert_eq!(run_once(&pool, &job).await, Outcome::Ran(0));
    assert_eq!(messages().await, of_all);
}

/// The first read finds no free connection, as in the first minute after a startup.
struct FirstReadFails {
    companies: PartyCompanyDirectory,
    failed: AtomicBool,
}

#[async_trait]
impl CompanyDirectory for FirstReadFails {
    async fn find(&self, company_id: Uuid) -> Result<Option<DirectoryCompany>, UseCaseError> {
        if !self.failed.swap(true, Ordering::SeqCst) {
            return Err(RepositoryError::from(sqlx::Error::PoolTimedOut).into());
        }
        CompanyDirectory::find(&self.companies, company_id).await
    }
}

#[sqlx::test]
async fn a_company_that_could_not_be_read_is_not_a_finished_run(pool: PgPool) {
    let [company_id, _] = migrated(&pool).await;
    employee(&pool, company_id, Some("2026-03-15")).await;
    let companies = Arc::new(FirstReadFails {
        companies: PartyCompanyDirectory::new(pool.clone()),
        failed: AtomicBool::new(false),
    });
    let minute = Duration::from_secs(60);
    let job = Job::new("test.terminations", minute, minute, move |pool, id| {
        let companies = companies.clone();
        Box::pin(async move {
            Ok(staff::publish_terminations(pool, companies, id)
                .await?
                .published)
        })
    })
    .once();

    assert_eq!(run_once(&pool, &job).await, Outcome::NoConnection);
    assert_eq!(sent(&pool, "EmployeeTerminated").await, 0);
    assert_eq!(run_once(&pool, &job).await, Outcome::Ran(1));
    assert_eq!(run_once(&pool, &job).await, Outcome::Ran(0));
    assert_eq!(sent(&pool, "EmployeeTerminated").await, 1);
}
