use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::value_objects::Permission;
use shared_kernel::{DomainError, Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{INBOX, corrupt};
use crate::application::repositories::traits::integration_key_repository::{
    IntegrationKeyRepository, KEYS_OF_A_COMPANY_CONFLICT,
};
use crate::enterprise::entities::integration_key::{
    IntegrationKey, IntegrationKeyRecord, KEYS_OF_A_COMPANY,
};
use crate::enterprise::value_objects::secret::SecretHash;

macro_rules! select_keys {
    () => {
        "SELECT id, company_id, name, secret_hash, last_four, permissions, created_by,
                created_at, revoked_at
         FROM auth.integration_keys"
    };
}

#[derive(sqlx::FromRow)]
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

fn stored_permission(value: &str) -> Result<Permission, DomainError> {
    Permission::new(value, &[value])
}

impl IntegrationKeyRow {
    fn into_key(self) -> Result<IntegrationKey, RepositoryError> {
        IntegrationKey::restore(IntegrationKeyRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            secret_hash: SecretHash::restore(&self.secret_hash).map_err(corrupt)?,
            last_four: self.last_four,
            permissions: self
                .permissions
                .iter()
                .map(|value| stored_permission(value))
                .collect::<Result<_, _>>()
                .map_err(corrupt)?,
            created_by: self.created_by,
            created_at: self.created_at,
            revoked_at: self.revoked_at,
        })
        .map_err(corrupt)
    }
}

fn permissions_of(key: &IntegrationKey) -> Vec<&str> {
    key.permissions().iter().map(Permission::as_str).collect()
}

pub struct PgIntegrationKeyRepository {
    pool: PgPool,
}

impl PgIntegrationKeyRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// The company's creations wait for one another until the end of the transaction, so two at once
/// don't both take the last place.
async fn check_place(conn: &mut PgConnection, company_id: Uuid) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("auth.integration_keys.company:{company_id}"))
        .execute(&mut *conn)
        .await?;
    let keys: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth.integration_keys WHERE company_id = $1 AND revoked_at IS NULL",
    )
    .bind(company_id)
    .fetch_one(conn)
    .await?;
    if keys >= KEYS_OF_A_COMPANY {
        return Err(RepositoryError::Conflict(
            KEYS_OF_A_COMPANY_CONFLICT.to_string(),
        ));
    }
    Ok(())
}

#[async_trait]
impl IntegrationKeyRepository for PgIntegrationKeyRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IntegrationKey>, RepositoryError> {
        sqlx::query_as::<_, IntegrationKeyRow>(concat!(
            select_keys!(),
            " WHERE company_id = $1 AND id = $2 AND revoked_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(IntegrationKeyRow::into_key)
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<IntegrationKey>, RepositoryError> {
        let items = sqlx::query_as::<_, IntegrationKeyRow>(concat!(
            select_keys!(),
            " WHERE company_id = $1 AND revoked_at IS NULL
              ORDER BY created_at DESC, id DESC LIMIT $2 OFFSET $3"
        ))
        .bind(company_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(IntegrationKeyRow::into_key)
        .collect::<Result<_, _>>()?;

        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.integration_keys
             WHERE company_id = $1 AND revoked_at IS NULL",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;

        Ok(Page { items, total })
    }

    async fn active_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT id FROM auth.integration_keys
             WHERE company_id = $1 AND revoked_at IS NULL ORDER BY id",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM auth.integration_keys
               WHERE company_id = $1 AND name = $2 AND revoked_at IS NULL
                 AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(company_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn register(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        check_place(&mut tx, key.company_id()).await?;
        sqlx::query(
            "INSERT INTO auth.integration_keys
               (id, company_id, name, secret_hash, last_four, permissions, created_by,
                created_at, revoked_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(key.id())
        .bind(key.company_id())
        .bind(key.name())
        .bind(key.secret_hash().as_str())
        .bind(key.last_four())
        .bind(permissions_of(key))
        .bind(key.created_by())
        .bind(key.created_at())
        .bind(key.revoked_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE auth.integration_keys SET name = $3, permissions = $4, revoked_at = $5
             WHERE id = $1 AND company_id = $2 AND revoked_at IS NULL",
        )
        .bind(key.id())
        .bind(key.company_id())
        .bind(key.name())
        .bind(permissions_of(key))
        .bind(key.revoked_at())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(RepositoryError::Conflict(
                "auth.integration_keys".to_string(),
            ));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn update(
        &self,
        previous: &IntegrationKey,
        key: &IntegrationKey,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE auth.integration_keys SET name = $3, permissions = $4
             WHERE id = $1 AND company_id = $2 AND revoked_at IS NULL
               AND name = $5 AND permissions @> $6 AND permissions <@ $6",
        )
        .bind(key.id())
        .bind(key.company_id())
        .bind(key.name())
        .bind(permissions_of(key))
        .bind(previous.name())
        .bind(permissions_of(previous))
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(RepositoryError::Conflict(
                "auth.integration_keys".to_string(),
            ));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn revoke(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        revoked_at: DateTime<Utc>,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }

        let revoked = sqlx::query(
            "UPDATE auth.integration_keys SET revoked_at = $3
             WHERE company_id = $1 AND id = ANY($2) AND revoked_at IS NULL",
        )
        .bind(company_id)
        .bind(ids)
        .bind(revoked_at)
        .execute(&mut *tx)
        .await?;
        if revoked.rows_affected() > 0 {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn count_of_company(&self, company_id: Uuid) -> Result<i64, RepositoryError> {
        Ok(
            sqlx::query_scalar("SELECT count(*) FROM auth.integration_keys WHERE company_id = $1")
                .bind(company_id)
                .fetch_one(&self.pool)
                .await?,
        )
    }

    async fn purge_company(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }

        let purged = sqlx::query("DELETE FROM auth.integration_keys WHERE company_id = $1")
            .bind(company_id)
            .execute(&mut *tx)
            .await?;
        if purged.rows_affected() > 0 {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::convert::Infallible;

    use shared_kernel::Caller;

    use super::*;
    use crate::enterprise::value_objects::secret::Secret;
    use crate::infra::database::testing::{migrate, outbox_types};

    const CATALOG: &[&str] = &["ticket:create", "ticket:read", "partner:read"];

    fn key(company_id: Uuid, name: &str, granted: &[&str]) -> IntegrationKey {
        let permissions: BTreeSet<Permission> = granted
            .iter()
            .map(|value| Permission::new(value, CATALOG).unwrap())
            .collect();
        let secret = Secret::generate(|bytes| {
            bytes.fill(3);
            Ok::<_, Infallible>(())
        })
        .unwrap();
        IntegrationKey::new(company_id, name, permissions, Uuid::now_v7(), &secret).unwrap()
    }

    fn action(key: &IntegrationKey) -> ActionPerformed {
        ActionPerformed::new(
            &Caller::system(None),
            "auth.integration_key.test",
            "integration_key",
            key.id(),
        )
    }

    async fn registered(repository: &PgIntegrationKeyRepository, key: &IntegrationKey) {
        repository.register(key, &action(key)).await.unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn registers_and_reads_a_key_with_its_action(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create", "ticket:read"]);

        registered(&repository, &stored).await;

        assert_eq!(
            repository
                .find_by_id(company_id, stored.id())
                .await
                .unwrap(),
            Some(stored.clone())
        );
        assert_eq!(
            repository
                .find_by_id(Uuid::now_v7(), stored.id())
                .await
                .unwrap(),
            None
        );
        assert_eq!(outbox_types(&pool).await, ["ActionPerformed"]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_has_fifty_keys_not_revoked_even_with_two_at_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let named = |name: &str| key(company_id, name, &["ticket:read"]);
        let mut revoked = named("Chave antiga");
        registered(&repository, &revoked).await;
        revoked.revoke(Utc::now());
        repository.save(&revoked, &action(&revoked)).await.unwrap();
        for number in 1..=49 {
            registered(&repository, &named(&format!("Chave {number}"))).await;
        }
        let (one, other) = (named("Balança"), named("Sistema da loja"));
        let (of_one, of_other) = (action(&one), action(&other));

        let (first, second) = tokio::join!(
            repository.register(&one, &of_one),
            repository.register(&other, &of_other)
        );

        assert_ne!(first.is_ok(), second.is_ok());
        assert!(matches!(
            first.and(second),
            Err(RepositoryError::Conflict(limit)) if limit == KEYS_OF_A_COMPANY_CONFLICT
        ));
        let of_another = key(Uuid::now_v7(), "Balança", &["ticket:read"]);
        registered(&repository, &of_another).await;
    }

    #[sqlx::test(migrations = false)]
    async fn the_name_is_unique_in_the_company_among_keys_not_revoked(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut first = key(company_id, "Balança", &["ticket:create"]);
        registered(&repository, &first).await;

        assert!(
            repository
                .name_taken(company_id, "Balança", None)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .name_taken(company_id, "Balança", Some(first.id()))
                .await
                .unwrap()
        );
        assert!(matches!(
            repository
                .register(
                    &key(company_id, "Balança", &["ticket:read"]),
                    &action(&first)
                )
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        registered(
            &repository,
            &key(Uuid::now_v7(), "Balança", &["ticket:read"]),
        )
        .await;

        first.revoke(Utc::now());
        repository.save(&first, &action(&first)).await.unwrap();
        assert!(
            !repository
                .name_taken(company_id, "Balança", None)
                .await
                .unwrap()
        );
        registered(&repository, &key(company_id, "Balança", &["ticket:read"])).await;
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_keys_not_revoked_newest_first(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let older = key(company_id, "A", &["ticket:create"]);
        let newer = key(company_id, "B", &["ticket:create"]);
        let mut revoked = key(company_id, "C", &["ticket:create"]);
        for stored in [&older, &newer, &revoked] {
            registered(&repository, stored).await;
        }
        revoked.revoke(Utc::now());
        repository.save(&revoked, &action(&revoked)).await.unwrap();

        let page = repository
            .list(company_id, &PageRequest::new(None, None).unwrap())
            .await
            .unwrap();

        assert_eq!(page.total, 2);
        assert_eq!(page.items, vec![newer, older]);
    }

    #[sqlx::test(migrations = false)]
    async fn save_changes_the_name_and_the_permissions_inside_the_company(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut stored = key(company_id, "Balança", &["ticket:create"]);
        registered(&repository, &stored).await;
        stored.rename("ERP").unwrap();
        stored
            .change_permissions(
                ["partner:read"]
                    .iter()
                    .map(|value| Permission::new(value, CATALOG).unwrap())
                    .collect(),
            )
            .unwrap();

        repository.save(&stored, &action(&stored)).await.unwrap();

        assert_eq!(
            repository
                .find_by_id(company_id, stored.id())
                .await
                .unwrap(),
            Some(stored.clone())
        );
        let foreign = IntegrationKey::restore(IntegrationKeyRecord {
            id: stored.id(),
            company_id: Uuid::now_v7(),
            name: "Fora".to_string(),
            secret_hash: stored.secret_hash().clone(),
            last_four: stored.last_four().to_string(),
            permissions: stored.permissions().clone(),
            created_by: stored.created_by(),
            created_at: stored.created_at(),
            revoked_at: None,
        })
        .unwrap();
        assert!(matches!(
            repository.save(&foreign, &action(&foreign)).await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn an_update_read_before_a_revocation_cannot_bring_the_key_back(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let original = key(company_id, "Balança", &["ticket:create"]);
        registered(&repository, &original).await;
        let mut stale = repository
            .find_by_id(company_id, original.id())
            .await
            .unwrap()
            .unwrap();
        let mut revoked = stale.clone();
        revoked.revoke(Utc::now());
        repository.save(&revoked, &action(&revoked)).await.unwrap();
        stale.rename("ERP").unwrap();

        let result = repository.save(&stale, &action(&stale)).await;

        assert!(result.is_err());
        assert_eq!(
            repository
                .find_by_id(company_id, original.id())
                .await
                .unwrap(),
            None
        );
        let revoked_at: Option<DateTime<Utc>> =
            sqlx::query_scalar("SELECT revoked_at FROM auth.integration_keys WHERE id = $1")
                .bind(original.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(revoked_at.is_some());
    }

    #[sqlx::test(migrations = false)]
    async fn an_update_read_before_another_update_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let original = key(company_id, "Balança", &["partner:read", "ticket:create"]);
        registered(&repository, &original).await;
        let mut first = original.clone();
        first
            .change_permissions(
                ["ticket:create"]
                    .iter()
                    .map(|value| Permission::new(value, CATALOG).unwrap())
                    .collect(),
            )
            .unwrap();
        repository
            .update(&original, &first, &action(&first))
            .await
            .unwrap();
        let mut second = original.clone();
        second.rename("ERP").unwrap();

        let result = repository
            .update(&original, &second, &action(&second))
            .await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
        assert_eq!(
            repository
                .find_by_id(company_id, original.id())
                .await
                .unwrap(),
            Some(first.clone())
        );
        let mut renamed = first.clone();
        renamed.rename("ERP").unwrap();
        repository
            .update(&first, &renamed, &action(&renamed))
            .await
            .unwrap();
        let mut late = first.clone();
        late.rename("Outra").unwrap();
        assert!(matches!(
            repository.update(&first, &late, &action(&late)).await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn revoke_records_the_inbox_entry_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let stored = key(company_id, "Balança", &["ticket:create"]);
        let foreign = key(Uuid::now_v7(), "Balança", &["ticket:create"]);
        registered(&repository, &stored).await;
        registered(&repository, &foreign).await;
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.CompanyRemoved",
        };
        let ids = repository.active_ids(company_id).await.unwrap();

        let first = repository
            .revoke(company_id, &ids, Utc::now(), &action(&stored), &entry)
            .await
            .unwrap();
        let second = repository
            .revoke(company_id, &ids, Utc::now(), &action(&stored), &entry)
            .await
            .unwrap();

        assert_eq!(ids, vec![stored.id()]);
        assert!(first);
        assert!(!second);
        assert!(repository.active_ids(company_id).await.unwrap().is_empty());
        assert_eq!(
            repository.active_ids(foreign.company_id()).await.unwrap(),
            vec![foreign.id()]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_company_deletes_all_its_keys_revoked_ones_included_once(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let active = key(company_id, "Balança", &["ticket:create"]);
        let revoked = key(company_id, "ERP", &["partner:read"]);
        let foreign = key(Uuid::now_v7(), "Balança", &["ticket:create"]);
        for stored in [&active, &revoked, &foreign] {
            registered(&repository, stored).await;
        }
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "auth.CompanyPurged",
        };
        repository
            .revoke(
                company_id,
                &[revoked.id()],
                Utc::now(),
                &action(&revoked),
                &InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "auth.CompanyRemoved",
                },
            )
            .await
            .unwrap();
        let purge = ActionPerformed::new(
            &Caller::system(None),
            "auth.company_purged",
            "company",
            company_id,
        );
        let actions_before = outbox_types(&pool).await.len();

        let first = repository
            .purge_company(company_id, &purge, &entry)
            .await
            .unwrap();
        let second = repository
            .purge_company(company_id, &purge, &entry)
            .await
            .unwrap();

        assert!(first);
        assert!(!second);
        assert_eq!(repository.count_of_company(company_id).await.unwrap(), 0);
        assert_eq!(
            repository
                .count_of_company(foreign.company_id())
                .await
                .unwrap(),
            1
        );
        assert_eq!(outbox_types(&pool).await.len(), actions_before + 1);
    }

    #[sqlx::test(migrations = false)]
    async fn purging_a_company_without_keys_writes_no_action(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgIntegrationKeyRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let purge = ActionPerformed::new(
            &Caller::system(None),
            "auth.company_purged",
            "company",
            company_id,
        );

        assert!(
            repository
                .purge_company(
                    company_id,
                    &purge,
                    &InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "auth.CompanyPurged",
                    },
                )
                .await
                .unwrap()
        );

        assert!(outbox_types(&pool).await.is_empty());
    }
}
