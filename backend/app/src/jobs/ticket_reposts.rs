use std::sync::Arc;
use std::time::Duration;

use super::{Job, MINUTE};
use crate::adapters::FinanceClosedMonths;

const FIRST_RUN_AFTER: Duration = Duration::from_secs(5 * 60);

pub fn job() -> Job {
    Job::new(
        "ticket_reposts",
        FIRST_RUN_AFTER,
        MINUTE,
        |pool, request_id| {
            let closed_months = Arc::new(FinanceClosedMonths::new(pool.clone()));
            Box::pin(weighing::repost_due_tickets(
                pool,
                closed_months,
                request_id,
            ))
        },
    )
    .quick()
}
