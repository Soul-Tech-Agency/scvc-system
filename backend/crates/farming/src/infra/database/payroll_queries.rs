use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct PayrollField {
    pub id: Uuid,
    pub name: String,
}

pub async fn find_field(
    pool: &PgPool,
    company_id: Uuid,
    field_id: Uuid,
) -> Result<Option<PayrollField>, RepositoryError> {
    Ok(sqlx::query_as(
        "SELECT id, name FROM farming.fields
         WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL",
    )
    .bind(company_id)
    .bind(field_id)
    .fetch_optional(pool)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::testing::migrate;

    async fn field(pool: &PgPool, company_id: Uuid, name: &str, removed: bool) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO farming.fields (id, company_id, name, area_m2, created_at, deleted_at)
             VALUES ($1, $2, $3, 10000, now(), CASE WHEN $4 THEN now() END)",
        )
        .bind(id)
        .bind(company_id)
        .bind(name)
        .bind(removed)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test(migrations = false)]
    async fn finds_a_field_of_the_company_not_removed_only(pool: PgPool) {
        migrate(&pool).await;
        let (company, elsewhere) = (Uuid::now_v7(), Uuid::now_v7());
        let ours = field(&pool, company, "Talhão 1", false).await;
        let removed = field(&pool, company, "Talhão 2", true).await;
        let theirs = field(&pool, elsewhere, "Talhão 3", false).await;

        assert_eq!(
            find_field(&pool, company, ours).await.unwrap(),
            Some(PayrollField {
                id: ours,
                name: "Talhão 1".to_string(),
            })
        );
        for id in [removed, theirs, Uuid::now_v7()] {
            assert_eq!(find_field(&pool, company, id).await.unwrap(), None);
        }
    }
}
