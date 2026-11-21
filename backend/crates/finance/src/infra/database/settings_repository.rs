use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::SettingsRepository;
use crate::enterprise::entities::Settings;

const ENSURE: &str = "INSERT INTO finance.settings (company_id) VALUES ($1) ON CONFLICT DO NOTHING RETURNING company_id";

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
    async fn get(
        &self,
        company_id: Uuid,
        seed: &ActionPerformed,
    ) -> Result<Settings, RepositoryError> {
        let row: Option<(i64, Option<i64>)> = sqlx::query_as(FIND)
            .bind(company_id)
            .fetch_optional(&self.pool)
            .await?;
        let (markup, fee) = match row {
            Some(row) => row,
            None => {
                let mut tx = self.pool.begin().await?;
                let inserted: Option<Uuid> = sqlx::query_scalar(ENSURE)
                    .bind(company_id)
                    .fetch_optional(&mut *tx)
                    .await?;
                if inserted.is_some() {
                    outbox::enqueue(&mut tx, seed, &[]).await?;
                }
                let row = sqlx::query_as(FIND)
                    .bind(company_id)
                    .fetch_one(&mut *tx)
                    .await?;
                tx.commit().await?;
                row
            }
        };
        Settings::restore(company_id, markup, fee).map_err(corrupt)
    }
}
