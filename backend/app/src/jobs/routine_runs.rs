use super::{AFTER_STARTUP, Job, MINUTE};

pub fn job() -> Job {
    Job::new(
        "routine_runs",
        AFTER_STARTUP,
        15 * MINUTE,
        |pool, request_id| Box::pin(tasks::create_routine_runs(pool, request_id)),
    )
    .quick()
}
