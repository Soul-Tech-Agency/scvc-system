use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{conflict, corrupt};
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::enterprise::entities::customer_tax_profile::{
    CustomerTaxProfile, CustomerTaxProfileRecord,
};
use crate::enterprise::value_objects::system_tax_profile::SystemTaxProfile;

const TABLE: &str = "fiscal.customer_tax_profiles";

macro_rules! select_profiles {
    () => {
        "SELECT id, company_id, name, system_key, created_at, deleted_at
         FROM fiscal.customer_tax_profiles"
    };
}

#[derive(sqlx::FromRow)]
struct TaxProfileRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    system_key: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl TaxProfileRow {
    fn into_profile(self) -> Result<CustomerTaxProfile, RepositoryError> {
        CustomerTaxProfile::restore(CustomerTaxProfileRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            system_key: self
                .system_key
                .as_deref()
                .map(str::parse::<SystemTaxProfile>)
                .transpose()
                .map_err(corrupt)?,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

async fn insert(
    conn: &mut PgConnection,
    profile: &CustomerTaxProfile,
) -> Result<bool, RepositoryError> {
    let inserted = sqlx::query(
        "INSERT INTO fiscal.customer_tax_profiles
           (id, company_id, name, system_key, created_at, deleted_at)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT DO NOTHING",
    )
    .bind(profile.id())
    .bind(profile.company_id())
    .bind(profile.name())
    .bind(profile.system_key().map(|key| key.as_str()))
    .bind(profile.created_at())
    .bind(profile.deleted_at())
    .execute(&mut *conn)
    .await?;
    Ok(inserted.rows_affected() == 1)
}

const IN_USE: &str = "SELECT EXISTS (
       SELECT 1 FROM fiscal.tax_rules
       WHERE company_id = $1 AND profile_id = $2 AND deleted_at IS NULL)
    OR EXISTS (
       SELECT 1 FROM fiscal.partner_tax_profiles
       WHERE company_id = $1 AND profile_id = $2)";

pub struct PgCustomerTaxProfileRepository {
    pool: PgPool,
}

impl PgCustomerTaxProfileRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CustomerTaxProfileRepository for PgCustomerTaxProfileRepository {
    async fn system_keys(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<SystemTaxProfile>, RepositoryError> {
        let keys: Vec<String> = sqlx::query_scalar(
            "SELECT system_key FROM fiscal.customer_tax_profiles
             WHERE company_id = $1 AND system_key IS NOT NULL",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        keys.iter()
            .map(|key| key.parse::<SystemTaxProfile>().map_err(corrupt))
            .collect()
    }

    async fn register_defaults(
        &self,
        profiles: &[CustomerTaxProfile],
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        for (profile, action) in profiles.iter().zip(actions) {
            if insert(&mut tx, profile).await? {
                outbox::enqueue(&mut tx, action, &[]).await?;
            }
        }
        tx.commit().await?;
        Ok(())
    }

    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CustomerTaxProfile>, RepositoryError> {
        sqlx::query_as::<_, TaxProfileRow>(concat!(
            select_profiles!(),
            " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(TaxProfileRow::into_profile)
        .transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<CustomerTaxProfile>, RepositoryError> {
        sqlx::query_as::<_, TaxProfileRow>(concat!(
            select_profiles!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TaxProfileRow::into_profile)
        .collect()
    }

    async fn system(
        &self,
        company_id: Uuid,
        key: SystemTaxProfile,
    ) -> Result<Option<CustomerTaxProfile>, RepositoryError> {
        sqlx::query_as::<_, TaxProfileRow>(concat!(
            select_profiles!(),
            " WHERE company_id = $1 AND system_key = $2 AND deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(key.as_str())
        .fetch_optional(&self.pool)
        .await?
        .map(TaxProfileRow::into_profile)
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CustomerTaxProfile>, RepositoryError> {
        let items = sqlx::query_as::<_, TaxProfileRow>(concat!(
            select_profiles!(),
            " WHERE company_id = $1 AND deleted_at IS NULL
              ORDER BY name, id LIMIT $2 OFFSET $3"
        ))
        .bind(company_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TaxProfileRow::into_profile)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM fiscal.customer_tax_profiles
             WHERE company_id = $1 AND deleted_at IS NULL",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM fiscal.customer_tax_profiles
               WHERE company_id = $1 AND name = $2 AND deleted_at IS NULL
                 AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(company_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(IN_USE)
            .bind(company_id)
            .bind(id)
            .fetch_one(&self.pool)
            .await?)
    }

    async fn register(
        &self,
        profile: &CustomerTaxProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO fiscal.customer_tax_profiles
               (id, company_id, name, system_key, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(profile.id())
        .bind(profile.company_id())
        .bind(profile.name())
        .bind(profile.system_key().map(|key| key.as_str()))
        .bind(profile.created_at())
        .bind(profile.deleted_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        profile: &CustomerTaxProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let stored: Option<Option<DateTime<Utc>>> = sqlx::query_scalar(
            "SELECT deleted_at FROM fiscal.customer_tax_profiles
             WHERE id = $1 AND company_id = $2 FOR UPDATE",
        )
        .bind(profile.id())
        .bind(profile.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        let Some(stored) = stored else {
            return Err(conflict(TABLE));
        };
        if stored.is_none() && profile.is_removed() {
            let used: bool = sqlx::query_scalar(IN_USE)
                .bind(profile.company_id())
                .bind(profile.id())
                .fetch_one(&mut *tx)
                .await?;
            if used {
                return Err(conflict("fiscal.tax_rules"));
            }
        }
        sqlx::query(
            "UPDATE fiscal.customer_tax_profiles SET name = $3, deleted_at = $4
             WHERE id = $1 AND company_id = $2",
        )
        .bind(profile.id())
        .bind(profile.company_id())
        .bind(profile.name())
        .bind(profile.deleted_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::tax_profile;
    use crate::infra::database::testing::{action, migrate, outbox_types};

    #[sqlx::test(migrations = false)]
    async fn the_defaults_are_created_once_even_when_asked_again(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCustomerTaxProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();

        for _ in 0..2 {
            let defaults = CustomerTaxProfile::defaults(company_id);
            let actions: Vec<ActionPerformed> = defaults
                .iter()
                .map(|profile| action(profile.id()))
                .collect();
            repository
                .register_defaults(&defaults, &actions)
                .await
                .unwrap();
        }

        assert_eq!(repository.system_keys(company_id).await.unwrap().len(), 3);
        assert_eq!(outbox_types(&pool).await.len(), 3);
        let page = repository
            .list(company_id, &PageRequest::new(None, None).unwrap())
            .await
            .unwrap();
        assert_eq!(
            page.items
                .iter()
                .map(CustomerTaxProfile::name)
                .collect::<Vec<_>>(),
            [
                "Empresa contribuinte do ICMS",
                "Não contribuinte",
                "Produtor rural"
            ]
        );
        assert!(
            repository
                .system(company_id, SystemTaxProfile::Taxpayer)
                .await
                .unwrap()
                .is_some()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_name_in_use_is_a_conflict_and_a_removed_one_is_free(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCustomerTaxProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut first = tax_profile(company_id, "Cooperativa");
        repository
            .register(&first, &action(first.id()))
            .await
            .unwrap();
        let second = tax_profile(company_id, "Cooperativa");

        assert!(matches!(
            repository.register(&second, &action(second.id())).await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "customer_tax_profiles_name_key"
        ));
        first.remove().unwrap();
        repository.save(&first, &action(first.id())).await.unwrap();
        repository
            .register(&second, &action(second.id()))
            .await
            .unwrap();
        assert!(
            repository
                .find_by_id(company_id, first.id())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            repository
                .find_many(company_id, &[first.id()])
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[sqlx::test(migrations = false)]
    async fn removing_a_profile_a_partner_uses_is_a_conflict(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCustomerTaxProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut profile = tax_profile(company_id, "Cooperativa");
        repository
            .register(&profile, &action(profile.id()))
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.partner_tax_profiles (company_id, partner_id, profile_id)
             VALUES ($1, $2, $3)",
        )
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(profile.id())
        .execute(&pool)
        .await
        .unwrap();

        assert!(repository.in_use(company_id, profile.id()).await.unwrap());
        profile.remove().unwrap();
        assert!(matches!(
            repository.save(&profile, &action(profile.id())).await,
            Err(RepositoryError::Conflict(_))
        ));
    }
}
