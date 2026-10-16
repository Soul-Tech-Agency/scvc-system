use super::{AFTER_STARTUP, DAY, Job};

pub fn job() -> Job {
    Job::new("auth_clean_up", AFTER_STARTUP, DAY, |pool, request_id| {
        Box::pin(auth::clean_up(pool, request_id))
    })
}
