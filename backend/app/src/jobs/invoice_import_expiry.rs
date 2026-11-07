use std::sync::Arc;

use super::{AFTER_STARTUP, HOUR, Job};
use crate::adapters::fiscal_ports;

pub fn job(
    gateways: fiscal::FiscalGateways,
    file_storage: Arc<dyn shared_kernel::storage::FileStorage>,
) -> Job {
    Job::new(
        "invoice_import_expiry",
        AFTER_STARTUP,
        HOUR,
        move |pool, _request_id| {
            let ports = fiscal_ports(&pool);
            let gateways = gateways.clone();
            let file_storage = file_storage.clone();
            Box::pin(async move {
                fiscal::expire_invoice_imports(pool, ports, gateways, file_storage)
                    .await
                    .map(|()| 0)
            })
        },
    )
}
