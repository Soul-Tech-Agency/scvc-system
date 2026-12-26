use super::{AFTER_STARTUP, Job, MINUTE};

pub fn job() -> Job {
    Job::new(
        "scheduled_company_purges",
        AFTER_STARTUP,
        MINUTE,
        |pool, request_id| Box::pin(party::start_scheduled_company_purges(pool, request_id)),
    )
    .quick()
}
