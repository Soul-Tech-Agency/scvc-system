use super::{AFTER_STARTUP, DAY, Job};

/// The back-fill of `FiscalNoteChanged` snapshots (ADR 0016 Decision 6): a one-off event replay
/// one minute after each startup, so finance's projection of the fiscal notes catches up. It is
/// idempotent; the events of later changes come from fiscal itself.
pub fn job() -> Job {
    Job::new(
        "fiscal_note_snapshots",
        AFTER_STARTUP,
        DAY,
        |pool, _request_id| Box::pin(fiscal::publish_fiscal_note_snapshots(pool)),
    )
    .once()
}
