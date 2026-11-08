use std::sync::Arc;

use shared_kernel::UseCaseError;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;

use crate::application::usecases::import::jobs::expand_zips;
use crate::infra::http::import_deps;
use crate::infra::{FiscalGateways, FiscalPorts};

pub async fn expand_invoice_import_zips(
    pool: PgPool,
    ports: FiscalPorts,
    gateways: FiscalGateways,
    file_storage: Arc<dyn FileStorage>,
) -> Result<usize, UseCaseError> {
    let deps = import_deps(&pool, &ports, gateways.engines().notes, file_storage);
    expand_zips(&deps).await
}
