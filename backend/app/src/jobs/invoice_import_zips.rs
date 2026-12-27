use std::sync::Arc;
use std::time::Duration;

use super::{AFTER_STARTUP, Job};
use crate::adapters::{ChecksPool, fiscal_ports};

pub(super) const EVERY: Duration = Duration::from_secs(10);

pub fn job(
    gateways: fiscal::FiscalGateways,
    file_storage: Arc<dyn shared_kernel::storage::FileStorage>,
) -> Job {
    Job::new(
        "invoice_import_zips",
        AFTER_STARTUP,
        EVERY,
        move |pool, _request_id| {
            let ports = fiscal_ports(&pool, &ChecksPool::new(&pool));
            Box::pin(fiscal::expand_invoice_import_zips(
                pool,
                ports,
                gateways.clone(),
                file_storage.clone(),
            ))
        },
    )
    .external()
}
