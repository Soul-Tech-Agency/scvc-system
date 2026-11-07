use std::sync::Arc;

use chrono::Utc;
use shared_kernel::UseCaseError;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;

use crate::application::usecases::import::jobs::expire_imports;
use crate::infra::http::import_deps;
use crate::infra::{FiscalGateways, FiscalPorts};

pub async fn expire_invoice_imports(
    pool: PgPool,
    ports: FiscalPorts,
    gateways: FiscalGateways,
    file_storage: Arc<dyn FileStorage>,
) -> Result<(), UseCaseError> {
    let deps = import_deps(&pool, &ports, gateways.engines().notes, file_storage);
    expire_imports(&deps, Utc::now()).await
}
