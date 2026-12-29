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
        let stored: Option<(bool, Option<i64>)> = sqlx::query_as(
            "SELECT approval_required, approval_from FROM procurement.settings WHERE company_id = $1",
        )
        .bind(company_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(match stored {
            Some((approval_required, approval_from)) => {
                Settings::restore(company_id, approval_required, approval_from)
            }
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
            "INSERT INTO procurement.settings (company_id, approval_required, approval_from)
             VALUES ($1, $2, $3)
             ON CONFLICT (company_id) DO UPDATE SET
                approval_required = EXCLUDED.approval_required,
                approval_from = EXCLUDED.approval_from",
        )
        .bind(settings.company_id())
        .bind(settings.approval_required())
        .bind(settings.approval_from())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
