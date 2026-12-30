use std::time::Duration;

use super::{Job, MINUTE};

const FIRST_RUN_AFTER: Duration = Duration::from_secs(5 * 60);

pub fn job() -> Job {
    Job::new(
        "ticket_reposts",
        FIRST_RUN_AFTER,
        MINUTE,
        |pool, request_id| Box::pin(weighing::repost_due_tickets(pool, request_id)),
    )
    .quick()
}
