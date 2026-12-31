use chrono::{DateTime, Utc};

use super::{AFTER_STARTUP, DAY, Job, RunFuture, certificate_expiry::until_next_at};

const RUNS_AT_HOUR: u32 = 0;
const RUNS_AT_MINUTE: u32 = 5;

fn run(pool: sqlx::PgPool, request_id: Option<uuid::Uuid>) -> RunFuture {
    Box::pin(async move {
        let companies =
            std::sync::Arc::new(crate::adapters::PartyCompanyDirectory::new(pool.clone()));
        let counts = staff::publish_terminations(pool, companies, request_id).await?;
        tracing::info!(
            companies = counts.companies,
            published = counts.published,
            failed = counts.failed,
            "employee terminations"
        );
        Ok(counts.published)
    })
}

/// The daily run at 00:05 Brasília time: the terminations whose effect day is today (#88).
pub fn daily(now: DateTime<Utc>) -> Job {
    Job::new(
        "employee_terminations",
        until_next_at(now, RUNS_AT_HOUR, RUNS_AT_MINUTE),
        DAY,
        run,
    )
    .quick()
}

/// One run a minute after startup, under its own lock, so a deploy or a downtime across 00:05
/// never leaves a former employee with the access for a day. Each termination is published once,
/// so the two runs never conflict.
pub fn at_startup() -> Job {
    Job::new("employee_terminations_startup", AFTER_STARTUP, DAY, run)
        .quick()
        .once()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use shared_kernel::events::EventEnvelope;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::super::{Outcome, run_once};
    use super::*;

    #[test]
    fn the_daily_run_waits_for_five_past_midnight_in_brasilia() {
        let job = daily("2026-11-30T12:00:00Z".parse().unwrap());

        assert_eq!(job.name, "employee_terminations");
        assert_eq!(job.first_run_after, Duration::from_secs(15 * 3600 + 5 * 60));
        assert_eq!(job.every, DAY);
    }

    #[test]
    fn the_startup_run_happens_once() {
        let job = at_startup();

        assert_eq!(job.first_run_after, AFTER_STARTUP);
        assert!(job.once);
    }

    async fn user(pool: &PgPool, name: &str, document: &str, phone: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.users (id, name, phone, document, confirmed_at, created_at)
             VALUES ($1, $2, $3, $4, now(), now())",
        )
        .bind(id)
        .bind(name)
        .bind(phone)
        .bind(document)
        .execute(pool)
        .await
        .unwrap();
        id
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

    async fn member(pool: &PgPool, company_id: Uuid, user_id: Uuid, role: &str, since: &str) {
        sqlx::query(
            "INSERT INTO party.members (id, company_id, user_id, role, created_at)
             VALUES ($1, $2, $3, $4, $5::timestamptz)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(user_id)
        .bind(role)
        .bind(since)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn employee(pool: &PgPool, company_id: Uuid, user_id: Uuid, terminated_on: &str) {
        sqlx::query(
            "INSERT INTO staff.employees
               (id, company_id, partner_id, kind, user_id, job_title, admitted_on, terminated_on,
                version, created_at)
             VALUES ($1, $2, $3, 'registered', $4, 'Operador', '2025-01-01', $5::date, 1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(terminated_on)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn deliver_terminations(pool: &PgPool) {
        let payloads: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = 'EmployeeTerminated'",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        let subscribers = party::subscribers(
            pool.clone(),
            std::sync::Arc::new(crate::adapters::StaffEmployeeLinks::new(pool.clone())),
            std::sync::Arc::new(shared_kernel::storage::InMemoryFileStorage::default()),
        );
        let subscriber = subscribers
            .iter()
            .find(|subscriber| subscriber.event_type() == "EmployeeTerminated")
            .unwrap();
        for payload in payloads {
            let event: EventEnvelope = serde_json::from_value(payload).unwrap();
            subscriber.handle(&event).await.unwrap();
        }
    }

    #[sqlx::test]
    async fn the_first_run_ends_the_access_of_who_left_but_not_of_an_owner_or_who_came_back(
        pool: PgPool,
    ) {
        party::migrate(&pool).await.unwrap();
        staff::migrate(&pool).await.unwrap();
        let carla = user(&pool, "Carla", "52998224725", "+5514999999991").await;
        let pedro = user(&pool, "Pedro", "11144477735", "+5514999999992").await;
        let lucas = user(&pool, "Lucas", "39053344705", "+5514999999993").await;
        let merchant = company(&pool, "11222333000181").await;
        let farm = company(&pool, "11444777000161").await;
        for company_id in [merchant, farm] {
            member(&pool, company_id, carla, "owner", "2025-01-01T12:00:00Z").await;
            member(
                &pool,
                company_id,
                pedro,
                "restricted",
                "2025-01-01T12:00:00Z",
            )
            .await;
        }
        member(&pool, merchant, lucas, "restricted", "2026-05-02T12:00:00Z").await;
        employee(&pool, merchant, carla, "2026-02-28").await;
        employee(&pool, merchant, pedro, "2026-03-15").await;
        employee(&pool, merchant, lucas, "2026-04-20").await;

        let first = run_once(&pool, &at_startup()).await;
        let again = run_once(&pool, &daily(Utc::now())).await;
        deliver_terminations(&pool).await;

        assert_eq!(first, Outcome::Ran(3));
        assert_eq!(again, Outcome::Ran(0));
        let ended: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT company_id, user_id FROM party.members WHERE deleted_at IS NOT NULL",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(ended, [(merchant, pedro)]);
        let handled: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM party.inbox WHERE subscriber = 'party.EmployeeTerminated'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(handled, 3);
        let removals: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'MemberRemoved'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(removals, 1);
    }
}
