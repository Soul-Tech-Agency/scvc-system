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
}
