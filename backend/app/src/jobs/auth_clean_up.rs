use super::{AFTER_STARTUP, DAY, Job};

pub fn job() -> Job {
    Job {
        name: "auth_clean_up",
        first_run_after: AFTER_STARTUP,
        every: DAY,
        run: |pool, request_id| Box::pin(auth::clean_up(pool, request_id)),
    }
}
