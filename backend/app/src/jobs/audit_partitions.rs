use std::time::Duration;

use super::{DAY, Job};

pub fn job() -> Job {
    Job {
        name: "audit_partitions",
        first_run_after: Duration::ZERO,
        every: DAY,
        run: |pool, request_id| Box::pin(audit::ensure_partitions(pool, request_id)),
    }
}
