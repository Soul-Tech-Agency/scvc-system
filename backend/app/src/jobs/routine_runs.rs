use std::sync::Arc;

use super::{AFTER_STARTUP, Job, MINUTE};
use crate::adapters::PartyCompanyDirectory;

pub fn job() -> Job {
    Job::new(
        "routine_runs",
        AFTER_STARTUP,
        15 * MINUTE,
        |pool, request_id| {
            let companies = Arc::new(PartyCompanyDirectory::new(pool.clone()));
            Box::pin(tasks::create_routine_runs(pool, companies, request_id))
        },
    )
    .quick()
}
