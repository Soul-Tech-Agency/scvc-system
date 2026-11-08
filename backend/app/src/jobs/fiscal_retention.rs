use std::sync::Arc;

use chrono::Utc;
use chrono_tz::America::Sao_Paulo;

use super::{AFTER_STARTUP, DAY, Job};

pub fn job(file_storage: Arc<dyn shared_kernel::storage::FileStorage>, enabled: bool) -> Job {
    Job::new(
        "fiscal_retention",
        AFTER_STARTUP,
        DAY,
        move |pool, _request_id| {
            let file_storage = file_storage.clone();
            Box::pin(async move {
                let today = Utc::now().with_timezone(&Sao_Paulo).date_naive();
                fiscal::purge_expired_fiscal_notes(pool, file_storage, today, enabled)
                    .await
                    .map(|purged| purged.notes + purged.objects)
            })
        },
    )
}
