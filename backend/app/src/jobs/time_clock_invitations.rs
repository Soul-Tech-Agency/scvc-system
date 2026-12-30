use super::{AFTER_STARTUP, DAY, Job};

/// Deletes the invitations to the time clock that nobody can use any more.
pub fn job() -> Job {
    Job::new(
        "time_clock_invitations",
        AFTER_STARTUP,
        DAY,
        |pool, request_id| Box::pin(staff::clear_time_clock_invitations(pool, request_id)),
    )
}
