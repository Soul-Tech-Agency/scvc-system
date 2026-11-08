use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

pub async fn find_employee_partner_ids(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT partner_id FROM staff.employees WHERE company_id = $1 ORDER BY partner_id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?)
}

/// The ids among `ids` of employees of the company that have salary terms (ADR 0015,
/// Erratum 3: the assistant gate refuses writes on them).
pub async fn find_employee_salary_flags(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_scalar(
        "SELECT employee_id FROM staff.employee_salaries
         WHERE company_id = $1 AND employee_id = ANY($2) ORDER BY employee_id",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?)
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::infra::database::testing::migrate;

    async fn employee(pool: &PgPool, company_id: Uuid, partner_id: Uuid, removed: bool) {
        sqlx::query(
            "INSERT INTO staff.employees
               (id, company_id, partner_id, kind, job_title, admitted_on, terminated_on, version,
                created_at, deleted_at)
             VALUES ($1, $2, $3, 'registered', 'Operador', '2025-01-01', $4, 1, $5, $6)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(partner_id)
        .bind(removed.then(|| chrono::NaiveDate::from_ymd_opt(2025, 6, 1).unwrap()))
        .bind(Utc::now())
        .bind(removed.then(Utc::now))
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn finds_every_partner_ever_employed_by_the_company_only(pool: PgPool) {
        migrate(&pool).await;
        let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
        let (current, former, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        employee(&pool, company, current, false).await;
        employee(&pool, company, former, true).await;
        employee(&pool, company, former, true).await;
        employee(&pool, elsewhere, other, false).await;

        let mut expected = vec![current, former];
        expected.sort();

        assert_eq!(
            find_employee_partner_ids(&pool, company).await.unwrap(),
            expected
        );
    }

    #[sqlx::test]
    async fn the_salary_flags_name_only_the_employees_of_the_company_with_terms(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let (with_terms, without) = (Uuid::now_v7(), Uuid::now_v7());
        for id in [with_terms, without] {
            sqlx::query(
                "INSERT INTO staff.employees
                   (id, company_id, partner_id, kind, job_title, admitted_on, version, created_at)
                 VALUES ($1, $2, $3, 'registered', 'Operador', '2025-01-01', 1, $4)",
            )
            .bind(id)
            .bind(company)
            .bind(Uuid::now_v7())
            .bind(Utc::now())
            .execute(&pool)
            .await
            .unwrap();
        }
        sqlx::query(
            "INSERT INTO staff.employee_salaries
               (employee_id, company_id, amount, due_rule, pay_day, category_id, starts_month, updated_at)
             VALUES ($1, $2, 100000, 'fifth_business_day', NULL, $3, '2026-11-01', $4)",
        )
        .bind(with_terms)
        .bind(company)
        .bind(Uuid::now_v7())
        .bind(Utc::now())
        .execute(&pool)
        .await
        .unwrap();

        let flagged = find_employee_salary_flags(&pool, company, &[with_terms, without])
            .await
            .unwrap();
        let other_company = find_employee_salary_flags(&pool, Uuid::now_v7(), &[with_terms])
            .await
            .unwrap();

        assert_eq!(flagged, [with_terms]);
        assert!(other_company.is_empty());
        assert!(
            find_employee_salary_flags(&pool, company, &[])
                .await
                .unwrap()
                .is_empty()
        );
    }
}
