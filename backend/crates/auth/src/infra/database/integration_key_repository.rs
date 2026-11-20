use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::value_objects::Permission;
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::{INBOX, corrupt, count, db_error};
use crate::application::repositories::traits::integration_key_repository::IntegrationKeyRepository;
use crate::enterprise::entities::integration_key::{IntegrationKey, IntegrationKeyFields};

pub(crate) struct PgIntegrationKeyRepository {
    pool: PgPool,
}

impl PgIntegrationKeyRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(FromRow)]
struct IntegrationKeyRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    secret_hash: String,
    last_four: String,
    permissions: Vec<String>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    revoked_at: Option<DateTime<Utc>>,
}

impl TryFrom<IntegrationKeyRow> for IntegrationKey {
    type Error = RepositoryError;

    fn try_from(row: IntegrationKeyRow) -> Result<Self, Self::Error> {
        let permissions = row
            .permissions
            .iter()
            .map(|value| Permission::new(value, &[value.as_str()]))
            .collect::<Result<Vec<_>, _>>()
            .map_err(corrupt)?;
        IntegrationKey::restore(IntegrationKeyFields {
            id: row.id,
            company_id: row.company_id,
            name: row.name,
            secret_hash: row.secret_hash,
            last_four: row.last_four,
            permissions,
            created_by: row.created_by,
            created_at: row.created_at,
            revoked_at: row.revoked_at,
        })
        .map_err(corrupt)
    }
}

fn permission_texts(key: &IntegrationKey) -> Vec<String> {
    key.permissions()
        .iter()
        .map(|permission| permission.as_str().to_string())
        .collect()
}

#[async_trait]
impl IntegrationKeyRepository for PgIntegrationKeyRepository {
    async fn exists_name(
        &self,
        company_id: Uuid,
        name: &str,
        except_id: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        sqlx::query_scalar(
            "SELECT EXISTS ( \
               SELECT 1 FROM auth.integration_keys \
               WHERE company_id = $1 AND name = $2 AND revoked_at IS NULL \
                 AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(company_id)
        .bind(name)
        .bind(except_id)
        .fetch_one(&self.pool)
        .await
        .map_err(db_error)
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IntegrationKey>, RepositoryError> {
        sqlx::query_as::<_, IntegrationKeyRow>(
            "SELECT id, company_id, name, secret_hash, last_four, permissions, created_by, \
                    created_at, revoked_at \
             FROM auth.integration_keys \
             WHERE id = $1 AND company_id = $2 AND revoked_at IS NULL",
        )
        .bind(id)
        .bind(company_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .map(IntegrationKey::try_from)
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<IntegrationKey>, RepositoryError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.integration_keys \
             WHERE company_id = $1 AND revoked_at IS NULL",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await
        .map_err(db_error)?;
        let rows = sqlx::query_as::<_, IntegrationKeyRow>(
            "SELECT id, company_id, name, secret_hash, last_four, permissions, created_by, \
                    created_at, revoked_at \
             FROM auth.integration_keys \
             WHERE company_id = $1 AND revoked_at IS NULL \
             ORDER BY created_at DESC, id DESC \
             LIMIT $2 OFFSET $3",
        )
        .bind(company_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let items = rows
            .into_iter()
            .map(IntegrationKey::try_from)
            .collect::<Result<_, _>>()?;
        Ok(Page { items, total })
    }

    async fn register(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        sqlx::query(
            "INSERT INTO auth.integration_keys \
               (id, company_id, name, secret_hash, last_four, permissions, created_by, \
                created_at, revoked_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(key.id())
        .bind(key.company_id())
        .bind(key.name())
        .bind(key.secret_hash())
        .bind(key.last_four())
        .bind(permission_texts(key))
        .bind(key.created_by())
        .bind(key.created_at())
        .bind(key.revoked_at())
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await.map_err(db_error)
    }

    async fn update(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let result = sqlx::query(
            "UPDATE auth.integration_keys SET name = $3, permissions = $4 \
             WHERE id = $1 AND company_id = $2 AND revoked_at IS NULL",
        )
        .bind(key.id())
        .bind(key.company_id())
        .bind(key.name())
        .bind(permission_texts(key))
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        if result.rows_affected() != 1 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await.map_err(db_error)?;
        Ok(true)
    }

    async fn revoke(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let result = sqlx::query(
            "UPDATE auth.integration_keys SET revoked_at = $3 \
             WHERE id = $1 AND company_id = $2 AND revoked_at IS NULL",
        )
        .bind(key.id())
        .bind(key.company_id())
        .bind(key.revoked_at())
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        if result.rows_affected() != 1 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await.map_err(db_error)?;
        Ok(true)
    }

    async fn count_active(&self, company_id: Uuid) -> Result<u64, RepositoryError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.integration_keys \
             WHERE company_id = $1 AND revoked_at IS NULL",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(count(total))
    }

    async fn revoke_company(
        &self,
        company_id: Uuid,
        now: DateTime<Utc>,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        sqlx::query(
            "UPDATE auth.integration_keys SET revoked_at = $2 \
             WHERE company_id = $1 AND revoked_at IS NULL",
        )
        .bind(company_id)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await.map_err(db_error)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;

    use super::*;
    use crate::infra::database::test_support::{create_outbox, outbox_types};

    const CATALOG: &[&str] = &["ticket:create", "partner:read"];

    fn action() -> ActionPerformed {
        ActionPerformed::new(
            &Caller::system(None),
            "auth.test",
            "integration_key",
            Uuid::now_v7(),
        )
    }

    fn key(company_id: Uuid, name: &str) -> IntegrationKey {
        IntegrationKey::new(
            company_id,
            name,
            "hash".into(),
            "abcd".into(),
            CATALOG
                .iter()
                .map(|value| Permission::new(value, CATALOG).unwrap())
                .collect(),
            Uuid::now_v7(),
            Utc::now(),
        )
        .unwrap()
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    async fn registers_finds_and_lists_keys_of_the_company(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let first = key(company_id, "A");
        let second = key(company_id, "B");
        repository.register(&first, &action()).await.unwrap();
        repository.register(&second, &action()).await.unwrap();
        repository
            .register(&key(Uuid::now_v7(), "C"), &action())
            .await
            .unwrap();

        assert_eq!(
            repository.find(company_id, first.id()).await.unwrap(),
            Some(first.clone())
        );
        assert_eq!(
            repository.find(Uuid::now_v7(), first.id()).await.unwrap(),
            None
        );
        let page = repository
            .list(company_id, &PageRequest::new(None, None).unwrap())
            .await
            .unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(page.items, vec![second, first]);
        assert_eq!(outbox_types(&pool).await.len(), 3);
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    async fn names_are_unique_among_active_keys_of_a_company(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool);
        let company_id = Uuid::now_v7();
        let mut first = key(company_id, "Balança");
        repository.register(&first, &action()).await.unwrap();

        assert!(
            repository
                .exists_name(company_id, "Balança", None)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .exists_name(company_id, "Balança", Some(first.id()))
                .await
                .unwrap()
        );
        assert!(
            !repository
                .exists_name(Uuid::now_v7(), "Balança", None)
                .await
                .unwrap()
        );
        assert!(matches!(
            repository.register(&key(company_id, "Balança"), &action()).await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "integration_keys_name_key"
        ));

        first.revoke(Utc::now());
        assert!(repository.revoke(&first, &action()).await.unwrap());
        assert!(
            !repository
                .exists_name(company_id, "Balança", None)
                .await
                .unwrap()
        );
        repository
            .register(&key(company_id, "Balança"), &action())
            .await
            .unwrap();
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    async fn updates_and_revokes_only_active_keys(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool);
        let company_id = Uuid::now_v7();
        let mut stored = key(company_id, "Balança");
        repository.register(&stored, &action()).await.unwrap();

        stored.rename("Nova").unwrap();
        stored
            .change_permissions(vec![Permission::new("partner:read", CATALOG).unwrap()])
            .unwrap();
        assert!(repository.update(&stored, &action()).await.unwrap());
        assert_eq!(
            repository.find(company_id, stored.id()).await.unwrap(),
            Some(stored.clone())
        );

        stored.revoke(Utc::now());
        assert!(repository.revoke(&stored, &action()).await.unwrap());
        assert!(!repository.revoke(&stored, &action()).await.unwrap());
        assert!(!repository.update(&stored, &action()).await.unwrap());
        assert_eq!(
            repository.find(company_id, stored.id()).await.unwrap(),
            None
        );
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    async fn revokes_every_key_of_a_company_once_per_event(pool: PgPool) {
        create_outbox(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool);
        let company_id = Uuid::now_v7();
        let other = Uuid::now_v7();
        repository
            .register(&key(company_id, "A"), &action())
            .await
            .unwrap();
        repository
            .register(&key(company_id, "B"), &action())
            .await
            .unwrap();
        repository
            .register(&key(other, "A"), &action())
            .await
            .unwrap();
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.CompanyRemoved",
        };

        assert_eq!(repository.count_active(company_id).await.unwrap(), 2);
        assert!(
            repository
                .revoke_company(company_id, Utc::now(), &action(), &entry)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .revoke_company(company_id, Utc::now(), &action(), &entry)
                .await
                .unwrap()
        );

        assert_eq!(repository.count_active(company_id).await.unwrap(), 0);
        assert_eq!(repository.count_active(other).await.unwrap(), 1);
    }
}
