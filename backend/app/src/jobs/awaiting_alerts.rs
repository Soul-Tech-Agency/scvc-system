use super::{AFTER_STARTUP, Job, MINUTE};

pub fn job() -> Job {
    Job::new(
        "awaiting_alerts",
        AFTER_STARTUP,
        MINUTE,
        |pool, request_id| Box::pin(weighing::dispatch_awaiting_alerts(pool, request_id)),
    )
    .quick()
}
