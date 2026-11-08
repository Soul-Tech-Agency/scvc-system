use std::sync::Arc;

use shared_kernel::UseCaseError;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;

use crate::application::usecases::invoice::maintenance::{Moved, move_files, publish_snapshots};
use crate::infra::database::note_maintenance::PgNoteMaintenance;

pub async fn move_invoice_files(
    pool: PgPool,
    file_storage: Arc<dyn FileStorage>,
) -> Result<Moved, UseCaseError> {
    move_files(&PgNoteMaintenance::new(pool), file_storage.as_ref(), 50).await
}

pub async fn publish_fiscal_note_snapshots(pool: PgPool) -> Result<usize, UseCaseError> {
    publish_snapshots(&PgNoteMaintenance::new(pool)).await
}
