use std::sync::Arc;

use super::{AFTER_STARTUP, Job, MINUTE};
use crate::adapters::{PartyCompanyDocument, company_data_sources};

pub fn job(file_storage: Arc<dyn shared_kernel::storage::FileStorage>) -> Job {
    Job::new(
        "company_exports",
        AFTER_STARTUP,
        MINUTE,
        move |pool, request_id| {
            let directory = Arc::new(PartyCompanyDocument::new(pool.clone()));
            let sources = company_data_sources(&pool);
            Box::pin(data_export::build_company_exports(
                pool,
                request_id,
                directory,
                sources,
                file_storage.clone(),
            ))
        },
    )
}
