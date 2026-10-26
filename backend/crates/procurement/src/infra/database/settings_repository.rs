use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::settings_repository::SettingsRepository;
use crate::enterprise::entities::settings::Settings;

pub struct PgSettingsRepository {
    pool: PgPool,
}

impl PgSettingsRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SettingsRepository for PgSettingsRepository {
    async fn get(&self, company_id: Uuid) -> Result<Settings, RepositoryError> {
        let approval_required: Option<bool> = sqlx::query_scalar(
            "SELECT approval_required FROM procurement.settings WHERE company_id = $1",
        )
        .bind(company_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(match approval_required {
            Some(approval_required) => Settings::restore(company_id, approval_required),
            None => Settings::defaults(company_id),
        })
    }

    async fn save(
        &self,
        settings: &Settings,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO procurement.settings (company_id, approval_required) VALUES ($1, $2)
             ON CONFLICT (company_id) DO UPDATE SET approval_required = EXCLUDED.approval_required",
        )
        .bind(settings.company_id())
        .bind(settings.approval_required())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
