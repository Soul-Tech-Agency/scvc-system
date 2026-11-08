use std::sync::Arc;

use super::{AFTER_STARTUP, HOUR, Job};

pub fn job(file_storage: Arc<dyn shared_kernel::storage::FileStorage>) -> Job {
    Job::new(
        "invoice_files_move",
        AFTER_STARTUP,
        HOUR,
        move |pool, _request_id| {
            let file_storage = file_storage.clone();
            Box::pin(async move {
                fiscal::move_invoice_files(pool, file_storage)
                    .await
                    .map(|report| report.moved + report.mismatched)
            })
        },
    )
}
