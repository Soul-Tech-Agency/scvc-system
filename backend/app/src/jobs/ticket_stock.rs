use std::sync::Arc;

use super::{AFTER_STARTUP, Job, MINUTE};
use crate::adapters::{FinanceClosedMonths, FiscalNoteSupplies};

pub fn job() -> Job {
    Job::new("ticket_stock", AFTER_STARTUP, MINUTE, |pool, request_id| {
        let closed_months = Arc::new(FinanceClosedMonths::new(pool.clone()));
        let note_supplies = Arc::new(FiscalNoteSupplies::new(&pool));
        Box::pin(weighing::request_ticket_stock(
            pool,
            closed_months,
            note_supplies,
            request_id,
        ))
    })
    .quick()
}
