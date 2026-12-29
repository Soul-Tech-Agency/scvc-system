use std::sync::Arc;

use super::{AFTER_STARTUP, Job, MINUTE};
use crate::adapters::FinanceClosedMonths;

pub fn job() -> Job {
    Job::new("ticket_stock", AFTER_STARTUP, MINUTE, |pool, request_id| {
        let closed_months = Arc::new(FinanceClosedMonths::new(pool.clone()));
        Box::pin(weighing::request_ticket_stock(
            pool,
            closed_months,
            request_id,
        ))
    })
    .quick()
}
