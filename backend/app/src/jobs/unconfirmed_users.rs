use super::{AFTER_STARTUP, DAY, Job};

pub fn job() -> Job {
    Job::new(
        "unconfirmed_users",
        AFTER_STARTUP,
        DAY,
        |pool, request_id| Box::pin(party::purge_unconfirmed_users(pool, request_id)),
    )
}
