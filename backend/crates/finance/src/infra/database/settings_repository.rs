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
        type Row = (
            i64,
            Option<i64>,
            Option<i32>,
            Option<i32>,
            Option<i32>,
            bool,
        );
        let row: Option<Row> = sqlx::query_as(
            "SELECT withdrawal_markup_per_sack, drying_cleaning_fee_per_sack,
                    buyer_payment_business_days, producer_payment_business_days,
                    shortfall_charge_term_business_days, shareholder_withdrawals_fee_free
             FROM finance.settings WHERE company_id = $1",
        )
        .bind(company_id)
        .fetch_optional(&self.pool)
        .await?;
        let shareholders: Vec<Uuid> = sqlx::query_scalar(
            "SELECT partner_id FROM finance.settings_shareholders WHERE company_id = $1",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        let mut settings = match row {
            Some((markup, fee, buyer_days, producer_days, shortfall_days, fee_free)) => {
                let mut settings = Settings::restore(company_id, markup, fee).map_err(corrupt)?;
                settings
                    .set_buyer_payment_days(buyer_days)
                    .map_err(corrupt)?;
                settings
                    .set_producer_payment_days(producer_days)
                    .map_err(corrupt)?;
                settings
                    .set_shortfall_charge_term(shortfall_days)
                    .map_err(corrupt)?;
                settings.set_shareholder_withdrawals_fee_free(fee_free);
                settings
            }
            None => Settings::defaults(company_id),
        };
        settings.set_shareholders(shareholders);
        Ok(settings)
    }
}
