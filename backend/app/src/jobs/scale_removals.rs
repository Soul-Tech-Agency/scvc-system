use std::sync::Arc;

use super::{AFTER_STARTUP, Job, MINUTE};
use crate::adapters::{FinanceClosedMonths, FinanceTicketLinkDirectory, FiscalNoteSupplies};

pub fn job() -> Job {
    let cursor = Arc::new(weighing::ScaleChangesCursor::default());
    Job::new(
        "scale_removals",
        AFTER_STARTUP,
        MINUTE,
        move |pool, request_id| {
            let links = Arc::new(FinanceTicketLinkDirectory::new(pool.clone()));
            let closed_months = Arc::new(FinanceClosedMonths::new(pool.clone()));
            let note_supplies = Arc::new(FiscalNoteSupplies::new(&pool));
            Box::pin(weighing::resolve_scale_removals(
                pool,
                links,
                closed_months,
                note_supplies,
                request_id,
                cursor.clone(),
            ))
        },
    )
    .quick()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_job_runs_every_minute() {
        let job = job();

        assert_eq!(job.name, "scale_removals");
        assert_eq!(job.first_run_after, AFTER_STARTUP);
        assert_eq!(job.every, MINUTE);
    }
}
