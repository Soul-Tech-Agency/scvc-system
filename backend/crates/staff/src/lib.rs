mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::ports::company_directory::{CompanyDirectory, DirectoryCompany};
pub use application::ports::membership_directory::MembershipDirectory;
pub use application::ports::partner_directory::{DirectoryPartner, PartnerDirectory};
pub use infra::database::export::export_company;
pub use infra::database::queries::{
    EmployeePartners, EmployeePerson, find_employee_partner_ids, find_employee_people,
};
pub use infra::events::subscribers;
pub use infra::http::{ApiDoc, router};

pub const PERMISSIONS: &[&str] = &[
    "employee:create",
    "employee:read",
    "employee:update",
    "employee:delete",
    "time_punch:read",
    "time_punch:update",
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
    fn exports_the_permissions_of_the_first_slice() {
        assert_eq!(
            PERMISSIONS,
            [
                "employee:create",
                "employee:read",
                "employee:update",
                "employee:delete",
                "time_punch:read",
                "time_punch:update",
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
    async fn migrate_keeps_its_history_in_the_staff_schema(pool: PgPool) {
        migrate(&pool).await.unwrap();

        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('staff._sqlx_migrations')::text")
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(table.as_deref(), Some("staff._sqlx_migrations"));
    }

    async fn refused_by(
        statement: sqlx::query::Query<'_, Postgres, sqlx::postgres::PgArguments>,
        pool: &PgPool,
    ) -> String {
        match statement.execute(pool).await {
            Err(sqlx::Error::Database(error)) => error.constraint().unwrap_or("none").to_string(),
            Err(other) => panic!("expected a constraint, got {other:?}"),
            Ok(_) => "accepted".to_string(),
        }
    }

    fn employee<'q>(
        partner_id: Uuid,
        user_id: Option<Uuid>,
        kind: &'q str,
        terminated_on: Option<&'q str>,
    ) -> sqlx::query::Query<'q, Postgres, sqlx::postgres::PgArguments> {
        sqlx::query(
            "INSERT INTO staff.employees
               (id, company_id, partner_id, kind, user_id, job_title, admitted_on, terminated_on,
                version, created_at)
             VALUES ($1, $2, $3, $4, $5, 'Operador', '2026-01-01', $6::date, 1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::nil())
        .bind(partner_id)
        .bind(kind)
        .bind(user_id)
        .bind(terminated_on)
    }

    #[sqlx::test(migrations = false)]
    async fn the_schema_refuses_what_the_entities_refuse(pool: PgPool) {
        migrate(&pool).await.unwrap();
        let partner = Uuid::now_v7();
        let user = Uuid::now_v7();

        let cases = [
            (
                employee(Uuid::now_v7(), None, "intern", None),
                "employees_kind_check",
            ),
            (
                employee(Uuid::now_v7(), None, "registered", Some("2025-12-31")),
                "employees_terminated_on_check",
            ),
            (
                employee(partner, Some(user), "registered", None),
                "accepted",
            ),
            (
                employee(partner, None, "registered", None),
                "employees_partner_key",
            ),
            (
                employee(Uuid::now_v7(), Some(user), "registered", None),
                "employees_user_key",
            ),
            (
                employee(partner, Some(user), "day_laborer", Some("2026-01-31")),
                "accepted",
            ),
        ];
        for (statement, expected) in cases {
            assert_eq!(refused_by(statement, &pool).await, expected);
        }

        let employee_id: Uuid =
            sqlx::query_scalar("SELECT id FROM staff.employees WHERE terminated_on IS NULL")
                .fetch_one(&pool)
                .await
                .unwrap();
        let punch = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO staff.time_punches
               (id, company_id, employee_id, punched_at, origin, version, created_at)
             VALUES ($1, $2, $3, now(), 'employee', 1, now())",
        )
        .bind(punch)
        .bind(Uuid::nil())
        .bind(employee_id)
        .execute(&pool)
        .await
        .unwrap();
        let adjustment = |kind: &'static str, before: bool, after: bool| {
            sqlx::query(
                "INSERT INTO staff.time_punch_adjustments
                   (id, company_id, punch_id, kind, before, after, reason, adjusted_by, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, 'Ajuste', $7, now())",
            )
            .bind(Uuid::now_v7())
            .bind(Uuid::nil())
            .bind(punch)
            .bind(kind)
            .bind(before.then(chrono::Utc::now))
            .bind(after.then(chrono::Utc::now))
            .bind(Uuid::now_v7())
        };
        let cases = [
            (
                adjustment("add", true, true),
                "time_punch_adjustments_times_check",
            ),
            (
                adjustment("change", false, true),
                "time_punch_adjustments_times_check",
            ),
            (
                adjustment("disregard", false, true),
                "time_punch_adjustments_times_check",
            ),
            (
                adjustment("remove", false, false),
                "time_punch_adjustments_kind_check",
            ),
            (adjustment("add", false, true), "accepted"),
            (adjustment("change", true, true), "accepted"),
            (adjustment("disregard", false, false), "accepted"),
        ];
        for (statement, expected) in cases {
            assert_eq!(refused_by(statement, &pool).await, expected);
        }

        let closing = |month: &'static str, reopened: bool| {
            sqlx::query(
                "INSERT INTO staff.time_sheet_closings
                   (id, company_id, employee_id, month, signed_on, closed_by, created_at,
                    reopened_at, reopened_by, reopen_reason)
                 VALUES ($1, $2, $3, $4::date, '2026-02-03', $5, now(), $6, $7, $8)",
            )
            .bind(Uuid::now_v7())
            .bind(Uuid::nil())
            .bind(employee_id)
            .bind(month)
            .bind(Uuid::now_v7())
            .bind(reopened.then(chrono::Utc::now))
            .bind(reopened.then(Uuid::now_v7))
            .bind(reopened.then_some("Ajuste"))
        };
        let cases = [
            (
                closing("2026-01-02", false),
                "time_sheet_closings_month_check",
            ),
            (closing("2026-01-01", true), "accepted"),
            (closing("2026-01-01", false), "accepted"),
            (
                closing("2026-01-01", false),
                "time_sheet_closings_month_key",
            ),
        ];
        for (statement, expected) in cases {
            assert_eq!(refused_by(statement, &pool).await, expected);
        }
        let half_reopened = sqlx::query(
            "INSERT INTO staff.time_sheet_closings
               (id, company_id, employee_id, month, signed_on, closed_by, created_at, reopened_at)
             VALUES ($1, $2, $3, '2026-03-01', '2026-04-03', $4, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::nil())
        .bind(employee_id)
        .bind(Uuid::now_v7());
        assert_eq!(
            refused_by(half_reopened, &pool).await,
            "time_sheet_closings_reopen_check"
        );
    }
}
