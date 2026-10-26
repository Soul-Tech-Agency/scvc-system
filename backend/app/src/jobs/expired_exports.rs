use std::sync::Arc;

use super::{AFTER_STARTUP, DAY, Job};

pub fn job(file_storage: Arc<dyn shared_kernel::storage::FileStorage>) -> Job {
    Job::new(
        "expired_exports",
        AFTER_STARTUP,
        DAY,
        move |pool, request_id| {
            Box::pin(data_export::expire_company_exports(
                pool,
                request_id,
                file_storage.clone(),
            ))
        },
    )
}
