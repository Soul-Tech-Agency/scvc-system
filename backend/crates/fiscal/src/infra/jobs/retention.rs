use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;

use crate::application::usecases::invoice::maintenance::{Purged, purge_expired_notes};
use crate::infra::database::note_maintenance::PgNoteMaintenance;

pub const RETENTION_PURGE_DEFAULT: bool = false;

pub async fn purge_expired_fiscal_notes(
    pool: PgPool,
    file_storage: Arc<dyn FileStorage>,
    today_brasilia: NaiveDate,
    enabled: bool,
) -> Result<Purged, UseCaseError> {
    purge_expired_notes(
        &PgNoteMaintenance::new(pool),
        file_storage.as_ref(),
        today_brasilia,
        enabled,
    )
    .await
}
