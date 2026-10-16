use std::time::Duration;

use super::{DAY, Job};

pub fn job() -> Job {
    Job::new(
        "audit_partitions",
        Duration::ZERO,
        DAY,
        |pool, request_id| Box::pin(audit::ensure_partitions(pool, request_id)),
    )
}
