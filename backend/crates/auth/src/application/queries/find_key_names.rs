use std::collections::HashMap;

use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

const FIND_KEY_NAMES: &str = "
SELECT id, name
FROM auth.integration_keys
WHERE company_id = $1 AND id = ANY($2)";

pub async fn find_key_names(
    pool: &PgPool,
    company_id: Uuid,
    key_ids: &[Uuid],
) -> Result<HashMap<Uuid, String>, RepositoryError> {
    if key_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, (Uuid, String)>(FIND_KEY_NAMES)
        .bind(company_id)
        .bind(key_ids)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};

    use super::*;

    async fn insert(
        pool: &PgPool,
        company_id: Uuid,
        name: &str,
        revoked_at: Option<DateTime<Utc>>,
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO auth.integration_keys \
             (id, company_id, name, secret_hash, last_four, permissions, created_by, created_at, revoked_at) \
             VALUES ($1, $2, $3, 'hash', 'abcd', ARRAY['ticket:create'], $4, now(), $5)",
        )
        .bind(id)
        .bind(company_id)
        .bind(name)
        .bind(Uuid::now_v7())
        .bind(revoked_at)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn finds_the_company_keys_revoked_included(pool: PgPool) {
        let company_id = Uuid::now_v7();
        let active = insert(&pool, company_id, "Balança", None).await;
        let revoked = insert(&pool, company_id, "Antiga", Some(Utc::now())).await;
        let other = insert(&pool, Uuid::now_v7(), "Outra empresa", None).await;
        let unknown = Uuid::now_v7();

        let names = find_key_names(&pool, company_id, &[active, revoked, other, unknown])
            .await
            .unwrap();

        assert_eq!(
            names,
            HashMap::from([
                (active, "Balança".to_string()),
                (revoked, "Antiga".to_string()),
            ])
        );
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn no_ids_reads_nothing(pool: PgPool) {
        insert(&pool, Uuid::now_v7(), "Balança", None).await;

        assert!(
            find_key_names(&pool, Uuid::now_v7(), &[])
                .await
                .unwrap()
                .is_empty()
        );
    }
}
