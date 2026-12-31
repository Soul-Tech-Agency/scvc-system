pub mod absence_repository;
pub mod company_data_repository;
pub mod employee_repository;
pub mod export;
pub mod payroll_queries;
#[cfg(test)]
mod qa_payroll_queries_tests;
pub mod queries;
pub mod salary_ledger_repository;
#[cfg(test)]
mod stored_values_tests;
pub mod termination_repository;
pub mod time_clock_invitation_repository;
pub mod time_punch_repository;
pub mod time_sheet_closing_repository;
pub mod work_schedule_repository;
pub mod write_idempotency;

use shared_kernel::{DomainError, RepositoryError};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::enterprise::value_objects::month::Month;

const INBOX: &str = "staff.inbox";

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

fn conflict(table: &str) -> RepositoryError {
    RepositoryError::Conflict(table.to_string())
}

/// Locks the employee's row and returns his last day, `None` while he has none, and the version of
/// his record.
async fn lock_employee(
    conn: &mut PgConnection,
    company_id: Uuid,
    employee_id: Uuid,
) -> Result<(Option<chrono::NaiveDate>, i64), RepositoryError> {
    let locked: Option<(Option<chrono::NaiveDate>, i64)> = sqlx::query_as(
        "SELECT terminated_on, version FROM staff.employees
         WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(employee_id)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?;
    locked.ok_or_else(|| conflict("staff.employees"))
}

async fn closed_months(
    conn: &mut PgConnection,
    company_id: Uuid,
    employee_id: Uuid,
) -> Result<Vec<Month>, RepositoryError> {
    let months: Vec<chrono::NaiveDate> = sqlx::query_scalar(
        "SELECT month FROM staff.time_sheet_closings
         WHERE company_id = $1 AND employee_id = $2 AND reopened_at IS NULL
         ORDER BY month",
    )
    .bind(company_id)
    .bind(employee_id)
    .fetch_all(&mut *conn)
    .await?;
    months
        .into_iter()
        .map(|month| Month::restore(month).map_err(corrupt))
        .collect()
}

async fn check_closed_months(
    conn: &mut PgConnection,
    company_id: Uuid,
    employee_id: Uuid,
    expected: &[Month],
) -> Result<(), RepositoryError> {
    let mut expected = expected.to_vec();
    expected.sort();
    if closed_months(conn, company_id, employee_id).await? == expected {
        Ok(())
    } else {
        Err(conflict("staff.time_sheet_closings"))
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use shared_kernel::Caller;
    use shared_kernel::events::ActionPerformed;
    use sqlx::PgPool;
    use uuid::Uuid;

    pub async fn migrate(pool: &PgPool) {
        let mut outbox = sqlx::migrate!("../../app/migrations");
        outbox.dangerous_set_table_name("outbox._sqlx_migrations");
        outbox.create_schema("outbox");
        outbox.run(pool).await.unwrap();
        crate::migrate(pool).await.unwrap();
    }

    pub fn action(entity_id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&Caller::system(None), "staff.test", "test", entity_id)
    }

    /// The payloads of the domain events of `event_type` in the outbox, oldest first.
    pub async fn events(pool: &PgPool, event_type: &str) -> Vec<serde_json::Value> {
        sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events WHERE event_type = $1
             ORDER BY created_at, id",
        )
        .bind(event_type)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    pub async fn actions(pool: &PgPool, action: &str) -> Vec<serde_json::Value> {
        sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events
             WHERE event_type = 'ActionPerformed' AND payload->'payload'->>'action' = $1
             ORDER BY created_at, id",
        )
        .bind(action)
        .fetch_all(pool)
        .await
        .unwrap()
    }
}
