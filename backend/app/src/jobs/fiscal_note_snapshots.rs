use std::time::Duration;

use super::{AFTER_STARTUP, Job};

pub(super) const EVERY: Duration = Duration::from_secs(5 * 60);

pub fn job() -> Job {
    Job::new(
        "fiscal_note_snapshots",
        AFTER_STARTUP,
        EVERY,
        |pool, _request_id| Box::pin(fiscal::publish_fiscal_note_snapshots(pool)),
    )
}
