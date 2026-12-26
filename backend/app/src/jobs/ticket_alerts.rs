use super::{AFTER_STARTUP, HOUR, Job};

pub fn job() -> Job {
    Job::new("ticket_alerts", AFTER_STARTUP, HOUR, |pool, request_id| {
        Box::pin(weighing::alert_awaiting_tickets(pool, request_id))
    })
    .quick()
}
