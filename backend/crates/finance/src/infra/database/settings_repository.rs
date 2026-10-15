use async_trait::async_trait;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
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
        let row: Option<(i64, Option<i64>)> = sqlx::query_as(
            "SELECT withdrawal_markup_per_sack, drying_cleaning_fee_per_sack
             FROM finance.settings WHERE company_id = $1",
        )
        .bind(company_id)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some((markup, fee)) => Settings::restore(company_id, markup, fee).map_err(corrupt),
            None => Ok(Settings::defaults(company_id)),
        }
    }
}
