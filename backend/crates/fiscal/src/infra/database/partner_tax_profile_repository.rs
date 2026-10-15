use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::conflict;
use crate::application::repositories::traits::partner_tax_profile_repository::PartnerTaxProfileRepository;
use crate::enterprise::entities::partner_tax_profile::PartnerTaxProfile;

pub async fn lock_profile(
    conn: &mut PgConnection,
    company_id: Uuid,
    profile_id: Uuid,
) -> Result<(), RepositoryError> {
    let found: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM fiscal.customer_tax_profiles
         WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL
         FOR SHARE",
    )
    .bind(profile_id)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?;
    match found {
        Some(_) => Ok(()),
        None => Err(conflict("fiscal.customer_tax_profiles")),
    }
}

pub struct PgPartnerTaxProfileRepository {
    pool: PgPool,
}

impl PgPartnerTaxProfileRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn rebuild((company_id, partner_id, profile_id): (Uuid, Uuid, Uuid)) -> PartnerTaxProfile {
    PartnerTaxProfile::new(company_id, partner_id, profile_id)
}

#[async_trait]
impl PartnerTaxProfileRepository for PgPartnerTaxProfileRepository {
    async fn find(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<Option<PartnerTaxProfile>, RepositoryError> {
        Ok(sqlx::query_as::<_, (Uuid, Uuid, Uuid)>(
            "SELECT company_id, partner_id, profile_id FROM fiscal.partner_tax_profiles
             WHERE company_id = $1 AND partner_id = $2",
        )
        .bind(company_id)
        .bind(partner_id)
        .fetch_optional(&self.pool)
        .await?
        .map(rebuild))
    }

    async fn list(
        &self,
        company_id: Uuid,
        profile_id: Option<Uuid>,
        page: &PageRequest,
    ) -> Result<Page<PartnerTaxProfile>, RepositoryError> {
        let items = sqlx::query_as::<_, (Uuid, Uuid, Uuid)>(
            "SELECT company_id, partner_id, profile_id FROM fiscal.partner_tax_profiles
             WHERE company_id = $1 AND ($2::uuid IS NULL OR profile_id = $2)
             ORDER BY partner_id LIMIT $3 OFFSET $4",
        )
        .bind(company_id)
        .bind(profile_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(rebuild)
        .collect();
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM fiscal.partner_tax_profiles
             WHERE company_id = $1 AND ($2::uuid IS NULL OR profile_id = $2)",
        )
        .bind(company_id)
        .bind(profile_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn set(
        &self,
        profile: &PartnerTaxProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_profile(&mut tx, profile.company_id(), profile.profile_id()).await?;
        sqlx::query(
            "INSERT INTO fiscal.partner_tax_profiles (company_id, partner_id, profile_id)
             VALUES ($1, $2, $3)
             ON CONFLICT (company_id, partner_id) DO UPDATE SET profile_id = EXCLUDED.profile_id",
        )
        .bind(profile.company_id())
        .bind(profile.partner_id())
        .bind(profile.profile_id())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn clear(
        &self,
        profile: &PartnerTaxProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "DELETE FROM fiscal.partner_tax_profiles WHERE company_id = $1 AND partner_id = $2",
        )
        .bind(profile.company_id())
        .bind(profile.partner_id())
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
    use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
    use crate::application::usecases::fixtures::tax_profile;
    use crate::infra::database::customer_tax_profile_repository::PgCustomerTaxProfileRepository;
    use crate::infra::database::testing::{action, migrate};

    #[sqlx::test(migrations = false)]
    async fn sets_changes_lists_and_clears_a_partners_profile(pool: PgPool) {
        migrate(&pool).await;
        let profiles = PgCustomerTaxProfileRepository::new(pool.clone());
        let repository = PgPartnerTaxProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let (cooperative, exporter) = (
            tax_profile(company_id, "Cooperativa"),
            tax_profile(company_id, "Exportadora"),
        );
        for profile in [&cooperative, &exporter] {
            profiles
                .register(profile, &action(profile.id()))
                .await
                .unwrap();
        }
        let partner_id = Uuid::now_v7();
        let set = PartnerTaxProfile::new(company_id, partner_id, cooperative.id());
        repository.set(&set, &action(partner_id)).await.unwrap();
        let changed = PartnerTaxProfile::new(company_id, partner_id, exporter.id());
        repository.set(&changed, &action(partner_id)).await.unwrap();

        let page = PageRequest::new(None, None).unwrap();
        assert_eq!(
            repository.find(company_id, partner_id).await.unwrap(),
            Some(changed)
        );
        assert_eq!(
            repository
                .list(company_id, Some(exporter.id()), &page)
                .await
                .unwrap()
                .total,
            1
        );
        assert_eq!(
            repository
                .list(company_id, Some(cooperative.id()), &page)
                .await
                .unwrap()
                .total,
            0
        );
        repository
            .clear(&changed, &action(partner_id))
            .await
            .unwrap();
        assert!(
            repository
                .find(company_id, partner_id)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_or_foreign_profile_cannot_be_set(pool: PgPool) {
        migrate(&pool).await;
        let profiles = PgCustomerTaxProfileRepository::new(pool.clone());
        let repository = PgPartnerTaxProfileRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut removed = tax_profile(company_id, "Antigo");
        profiles
            .register(&removed, &action(removed.id()))
            .await
            .unwrap();
        removed.remove().unwrap();
        profiles
            .save(&removed, &action(removed.id()))
            .await
            .unwrap();
        let foreign = tax_profile(Uuid::now_v7(), "De outra");
        profiles
            .register(&foreign, &action(foreign.id()))
            .await
            .unwrap();

        for profile_id in [removed.id(), foreign.id()] {
            let set = PartnerTaxProfile::new(company_id, Uuid::now_v7(), profile_id);
            assert!(matches!(
                repository.set(&set, &action(set.partner_id())).await,
                Err(RepositoryError::Conflict(_))
            ));
        }
    }
}
