use super::{AFTER_STARTUP, DAY, Job};

pub fn job() -> Job {
    Job {
        name: "unconfirmed_users",
        first_run_after: AFTER_STARTUP,
        every: DAY,
        run: |pool, request_id| Box::pin(party::purge_unconfirmed_users(pool, request_id)),
    }
}
