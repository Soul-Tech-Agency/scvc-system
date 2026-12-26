use std::sync::Arc;
use std::time::Duration;

use super::{AFTER_STARTUP, Job};

const EVERY: Duration = Duration::from_secs(5);

pub fn job(watch: Arc<monitoring::StreamWatch>) -> Job {
    Job::new(
        "stream_watch",
        AFTER_STARTUP,
        EVERY,
        move |_, request_id| {
            let watch = watch.clone();
            Box::pin(async move {
                let summary = watch.run(request_id).await?;
                Ok(summary.started + summary.stopped + summary.rejected + summary.kicked)
            })
        },
    )
    .quick()
    .quiet()
}
