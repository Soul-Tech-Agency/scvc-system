mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::ports::company_directory::CompanyDirectory;
pub use application::ports::employee_directory::{
    CurrentEmployee, EmployeeDirectory, EmployeePerson,
};
pub use application::ports::member_directory::{MemberDirectory, Person};
pub use application::queries::task::{TaskResponsible, TaskSummary};
pub use infra::create_routine_runs;
pub use infra::database::export::{count_export_rows, export_company_page};
pub use infra::database::queries::{find_task_responsibles, find_task_summaries};
pub use infra::database::write_idempotency::sweep_write_idempotency;
pub use infra::events::subscribers;
pub use infra::http::{ApiDoc, router};
pub use infra::{observation_attachment_precheck, task_file_precheck};

pub const PERMISSIONS: &[&str] = &[
    "sector:create",
    "sector:update",
    "sector:delete",
    "task:create",
    "task:read",
    "task:update",
    "observation:create",
    "observation:read",
    "observation:update",
    "routine:create",
    "routine:read",
    "routine:update",
    "routine:delete",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Permission;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn exports_exactly_the_permissions_the_module_doc_lists() {
        assert_eq!(
            PERMISSIONS,
            [
                "sector:create",
                "sector:update",
                "sector:delete",
                "task:create",
                "task:read",
                "task:update",
                "observation:create",
                "observation:read",
                "observation:update",
                "routine:create",
                "routine:read",
                "routine:update",
                "routine:delete",
            ]
        );
    }

    #[test]
    fn every_exported_permission_is_valid_in_its_own_catalog() {
        for permission in PERMISSIONS {
            assert!(
                Permission::new(permission, PERMISSIONS).is_ok(),
                "{permission}"
            );
        }
    }

    #[test]
    fn serves_farms_and_grain_merchants() {
        assert_eq!(
            COMPANY_KINDS,
            [CompanyKind::Farm, CompanyKind::GrainMerchant]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn migrate_keeps_its_history_in_the_tasks_schema(pool: PgPool) {
        migrate(&pool).await.unwrap();

        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('tasks._sqlx_migrations')::text")
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(table.as_deref(), Some("tasks._sqlx_migrations"));
    }

    async fn refused_by(statement: &str, pool: &PgPool) -> String {
        match sqlx::raw_sql(sqlx::AssertSqlSafe(statement.to_string()))
            .execute(pool)
            .await
        {
            Err(sqlx::Error::Database(error)) => error.constraint().unwrap_or("none").to_string(),
            Err(other) => panic!("expected a constraint, got {other:?}"),
            Ok(_) => "accepted".to_string(),
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_schema_refuses_what_the_entities_refuse(pool: PgPool) {
        migrate(&pool).await.unwrap();
        let company = Uuid::now_v7();
        let area = Uuid::now_v7();
        let sector = Uuid::now_v7();
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "INSERT INTO tasks.areas (id, company_id, name, created_at)
             VALUES ('{area}', '{company}', 'Barracão', now());
             INSERT INTO tasks.sectors (id, company_id, area_id, name, frequency_days, created_at)
             VALUES ('{sector}', '{company}', '{area}', 'Oficina', 7, now());"
        )))
        .execute(&pool)
        .await
        .unwrap();
        let task = |number: i64, status: &str, concluded: &str, reason: &str, origin: &str| {
            format!(
                "INSERT INTO tasks.tasks
                   (id, company_id, number, title, area_id, requester_id, priority, status,
                    concluded_on, cancel_reason, origin, origin_id, created_at)
                 VALUES ('{}', '{company}', {number}, 'Varrer', '{area}', '{}', 'medium',
                         '{status}', {concluded}, {reason}, {origin}, now())",
                Uuid::now_v7(),
                Uuid::now_v7(),
            )
        };
        let observation = Uuid::now_v7();
        let routine = |id: Uuid, recurrence: &str| {
            format!(
                "INSERT INTO tasks.routines
                   (id, company_id, title, area_id, recurrence, every_days, weekdays, start_date,
                    applies_from, created_at)
                 VALUES ('{id}', '{company}', 'Varrer', '{area}', {recurrence}, '2026-10-17',
                         '2026-10-17', now())"
            )
        };
        let varrer = Uuid::now_v7();
        let run = |status: &str| {
            format!(
                "INSERT INTO tasks.routine_runs
                   (id, company_id, routine_id, day, title, area_id, status, created_at)
                 VALUES ('{}', '{company}', '{varrer}', '2026-10-17', 'Varrer', '{area}',
                         '{status}', now())",
                Uuid::now_v7()
            )
        };

        let cases = [
            (
                format!(
                    "INSERT INTO tasks.areas (id, company_id, name, created_at)
                     VALUES ('{}', '{company}', 'BARRACÃO', now())",
                    Uuid::now_v7()
                ),
                "areas_name_key",
            ),
            (
                format!(
                    "INSERT INTO tasks.sectors (id, company_id, area_id, name, frequency_days, created_at)
                     VALUES ('{}', '{company}', '{area}', 'Galinheiro', 0, now())",
                    Uuid::now_v7()
                ),
                "sectors_frequency_days_check",
            ),
            (
                task(1, "done", "NULL", "NULL", "'manual', NULL"),
                "tasks_concluded_on_check",
            ),
            (
                task(1, "to_do", "NULL", "'Motivo'", "'manual', NULL"),
                "tasks_cancel_reason_check",
            ),
            (
                task(1, "to_do", "NULL", "NULL", "'observation', NULL"),
                "tasks_origin_id_check",
            ),
            (
                task(1, "feita", "NULL", "NULL", "'manual', NULL"),
                "tasks_status_check",
            ),
            (task(1, "to_do", "NULL", "NULL", "'manual', NULL"), "accepted"),
            (
                task(1, "to_do", "NULL", "NULL", "'manual', NULL"),
                "tasks_number_key",
            ),
            (
                task(2, "to_do", "NULL", "NULL", &format!("'observation', '{observation}'")),
                "accepted",
            ),
            (
                task(3, "to_do", "NULL", "NULL", &format!("'observation', '{observation}'")),
                "tasks_origin_id_key",
            ),
            (
                format!(
                    "INSERT INTO tasks.observations
                       (id, company_id, date, record_of, text, situation, author_id, created_at)
                     VALUES ('{}', '{company}', '2026-10-17', 'inspection', 'Visto', 'ok', '{}', now())",
                    Uuid::now_v7(),
                    Uuid::now_v7()
                ),
                "observations_sector_id_check",
            ),
            (
                format!(
                    "INSERT INTO tasks.observations
                       (id, company_id, date, record_of, sector_id, text, situation, author_id, created_at)
                     VALUES ('{}', '{company}', '2026-10-17', 'task', '{sector}', 'Visto', 'ok', '{}', now())",
                    Uuid::now_v7(),
                    Uuid::now_v7()
                ),
                "observations_record_of_id_check",
            ),
            (
                format!(
                    "INSERT INTO tasks.observations
                       (id, company_id, date, record_of, sector_id, text, situation, author_id, created_at)
                     VALUES ('{}', '{company}', '2026-10-17', 'inspection', '{sector}', 'Visto', 'grave', '{}', now())",
                    Uuid::now_v7(),
                    Uuid::now_v7()
                ),
                "observations_situation_check",
            ),
            (
                routine(Uuid::now_v7(), "'monthly', NULL, NULL"),
                "routines_recurrence_check",
            ),
            (
                routine(Uuid::now_v7(), "'every_n_days', 1, NULL"),
                "routines_every_days_check",
            ),
            (
                routine(Uuid::now_v7(), "'daily', 3, NULL"),
                "routines_every_days_check",
            ),
            (
                routine(Uuid::now_v7(), "'weekly', NULL, '{}'"),
                "routines_weekdays_check",
            ),
            (
                routine(Uuid::now_v7(), "'weekly', NULL, '{1,8}'"),
                "routines_weekdays_check",
            ),
            (
                routine(varrer, "'weekly', NULL, '{1,4}'"),
                "accepted",
            ),
            (run("feita"), "routine_runs_status_check"),
            (run("done"), "routine_runs_concluded_check"),
            (run("pending"), "accepted"),
            (run("pending"), "routine_runs_routine_day_key"),
        ];
        let mut found = Vec::new();
        for (statement, _) in &cases {
            found.push(refused_by(statement, &pool).await);
        }

        let expected: Vec<String> = cases
            .iter()
            .map(|(_, constraint)| constraint.to_string())
            .collect();
        assert_eq!(found, expected);
    }
}
