use super::{AFTER_STARTUP, Job, MINUTE};

pub fn job() -> Job {
    Job::new("ticket_stock", AFTER_STARTUP, MINUTE, |pool, request_id| {
        Box::pin(weighing::request_ticket_stock(pool, request_id))
    })
    .quick()
}
