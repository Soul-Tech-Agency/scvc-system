use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct PayrollEmployee {
    pub id: Uuid,
    pub partner_id: Uuid,
    pub kind: String,
    pub job_title: String,
    pub admitted_on: NaiveDate,
    pub terminated_on: Option<NaiveDate>,
    pub cost_center_id: Option<Uuid>,
}

pub async fn find_payroll_employees(
    pool: &PgPool,
    company_id: Uuid,
    ids: Option<&[Uuid]>,
) -> Result<Vec<PayrollEmployee>, RepositoryError> {
    let rows = match ids {
        Some([]) => Vec::new(),
        Some(ids) => {
            sqlx::query_as(
                "SELECT id, partner_id, kind, job_title, admitted_on, terminated_on,
                        cost_center_id
                 FROM staff.employees
                 WHERE company_id = $1 AND id = ANY($2)
                 ORDER BY admitted_on, id",
            )
            .bind(company_id)
            .bind(ids)
            .fetch_all(pool)
            .await?
        }
        None => {
            sqlx::query_as(
                "SELECT id, partner_id, kind, job_title, admitted_on, terminated_on,
                        cost_center_id
                 FROM staff.employees
                 WHERE company_id = $1 AND deleted_at IS NULL
                 ORDER BY admitted_on, id",
            )
            .bind(company_id)
            .fetch_all(pool)
            .await?
        }
    };
    Ok(rows)
}

/// The company's employees, not removed and whose work hasn't ended, whose sector is this cost center.
pub async fn count_employees_with_cost_center(
    pool: &PgPool,
    company_id: Uuid,
    cost_center_id: Uuid,
) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM staff.employees
         WHERE company_id = $1 AND cost_center_id = $2 AND deleted_at IS NULL
           AND (terminated_on IS NULL
                OR terminated_on >= (now() AT TIME ZONE 'America/Sao_Paulo')::date)",
    )
    .bind(company_id)
    .bind(cost_center_id)
    .fetch_one(pool)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::testing::migrate;

    async fn employee(
        pool: &PgPool,
        company_id: Uuid,
        kind: &str,
        terminated_on: Option<&str>,
        removed: bool,
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO staff.employees
               (id, company_id, partner_id, kind, job_title, admitted_on, terminated_on,
                version, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, 'Tratorista', '2025-03-01', $5::date, 1, now(),
                     CASE WHEN $6 THEN now() END)",
        )
        .bind(id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(kind)
        .bind(terminated_on)
        .bind(removed)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    fn ids(rows: &[PayrollEmployee]) -> Vec<Uuid> {
        rows.iter().map(|row| row.id).collect()
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_company_employees_not_removed_without_ids(pool: PgPool) {
        migrate(&pool).await;
        let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
        let registered = employee(&pool, company, "registered", None, false).await;
        let terminated = employee(&pool, company, "day_laborer", Some("2026-06-30"), false).await;
        employee(&pool, company, "registered", None, true).await;
        employee(&pool, elsewhere, "registered", None, false).await;

        let rows = find_payroll_employees(&pool, company, None).await.unwrap();

        let mut found = ids(&rows);
        found.sort();
        let mut expected = vec![registered, terminated];
        expected.sort();
        assert_eq!(found, expected);
        let row = rows.iter().find(|row| row.id == terminated).unwrap();
        assert_eq!(row.kind, "day_laborer");
        assert_eq!(row.job_title, "Tratorista");
        assert_eq!(row.admitted_on, "2025-03-01".parse().unwrap());
        assert_eq!(row.terminated_on, Some("2026-06-30".parse().unwrap()));
    }

    #[sqlx::test(migrations = false)]
    async fn counts_the_current_employees_of_a_sector_of_the_company(pool: PgPool) {
        migrate(&pool).await;
        let (company, elsewhere, sector) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let current = employee(&pool, company, "registered", None, false).await;
        employee(&pool, company, "registered", Some("2025-06-30"), false).await;
        employee(&pool, company, "registered", Some("2999-12-31"), false).await;
        employee(&pool, company, "registered", None, true).await;
        employee(&pool, elsewhere, "registered", None, false).await;
        sqlx::query("UPDATE staff.employees SET cost_center_id = $1")
            .bind(sector)
            .execute(&pool)
            .await
            .unwrap();
        employee(&pool, company, "registered", None, false).await;

        let count = count_employees_with_cost_center(&pool, company, sector)
            .await
            .unwrap();
        let rows = find_payroll_employees(&pool, company, Some(&[current]))
            .await
            .unwrap();

        assert_eq!(count, 2);
        assert_eq!(rows[0].cost_center_id, Some(sector));
    }

    #[sqlx::test(migrations = false)]
    async fn finds_the_ids_asked_for_removed_included_but_never_of_another_company(pool: PgPool) {
        migrate(&pool).await;
        let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
        let current = employee(&pool, company, "registered", None, false).await;
        let removed = employee(&pool, company, "registered", None, true).await;
        let theirs = employee(&pool, elsewhere, "registered", None, false).await;

        let rows = find_payroll_employees(
            &pool,
            company,
            Some(&[current, removed, theirs, Uuid::now_v7()]),
        )
        .await
        .unwrap();

        let mut found = ids(&rows);
        found.sort();
        let mut expected = vec![current, removed];
        expected.sort();
        assert_eq!(found, expected);
        assert!(
            find_payroll_employees(&pool, company, Some(&[]))
                .await
                .unwrap()
                .is_empty()
        );
    }
}
