use std::sync::Arc;
use std::time::Duration;

use super::{AFTER_STARTUP, Job};
use crate::adapters::{ChecksPool, fiscal_ports};

pub(super) const EVERY: Duration = Duration::from_secs(5 * 60);

pub fn job(gateways: fiscal::FiscalGateways) -> Job {
    let cursor = Arc::new(fiscal::ChecksCursor::default());
    Job::new(
        "notes_in_processing",
        AFTER_STARTUP,
        EVERY,
        move |pool, request_id| {
            let ports = fiscal_ports(&pool, &ChecksPool::new(&pool));
            Box::pin(fiscal::check_processing_invoices(
                pool,
                ports,
                gateways.clone(),
                request_id,
                cursor.clone(),
            ))
        },
    )
    .external()
}
