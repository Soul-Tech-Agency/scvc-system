use async_trait::async_trait;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::SettingsRepository;
use crate::enterprise::entities::Settings;

const ENSURE: &str = "INSERT INTO finance.settings (company_id) VALUES ($1) ON CONFLICT DO NOTHING";

const FIND: &str = "
SELECT withdrawal_markup_per_sack, drying_cleaning_fee_per_sack
FROM finance.settings WHERE company_id = $1";

pub(crate) struct PgSettingsRepository {
    pool: PgPool,
}

impl PgSettingsRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SettingsRepository for PgSettingsRepository {
    async fn get(&self, company_id: Uuid) -> Result<Settings, RepositoryError> {
        let row: Option<(i64, Option<i64>)> = sqlx::query_as(FIND)
            .bind(company_id)
            .fetch_optional(&self.pool)
            .await?;
        let (markup, fee) = match row {
            Some(row) => row,
            None => {
                sqlx::query(ENSURE)
                    .bind(company_id)
                    .execute(&self.pool)
                    .await?;
                sqlx::query_as(FIND)
                    .bind(company_id)
                    .fetch_one(&self.pool)
                    .await?
            }
        };
        Settings::restore(company_id, markup, fee).map_err(corrupt)
    }
}
