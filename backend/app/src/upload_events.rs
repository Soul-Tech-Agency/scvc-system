use std::error::Error;
use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::events::{
    CompanyPurged, Event, EventEnvelope, EventSubscriber, InboxEntry, MemberRemoved, UserPurged,
};
use shared_kernel::inbox;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;

type Handled = Result<(), Box<dyn Error + Send + Sync>>;

const INBOX: &str = "upload.inbox";

/// What the uploads in parts do when their member or their company goes (ADR 0029 D9).
pub fn subscribers(
    pool: PgPool,
    file_storage: Arc<dyn FileStorage>,
) -> Vec<Arc<dyn EventSubscriber>> {
    vec![
        Arc::new(MemberRemovedSubscriber { pool: pool.clone() }),
        Arc::new(UserPurgedSubscriber { pool: pool.clone() }),
        Arc::new(CompanyPurgedSubscriber { pool, file_storage }),
    ]
}

struct MemberRemovedSubscriber {
    pool: PgPool,
}

#[async_trait]
impl EventSubscriber for MemberRemovedSubscriber {
    fn name(&self) -> &'static str {
        "upload.MemberRemoved"
    }

    fn event_type(&self) -> &'static str {
        MemberRemoved::TYPE
    }

    /// Cancels the member's live uploads in the company. Those opened after the removal, by a
    /// member added back, stay.
    async fn handle(&self, event: &EventEnvelope) -> Handled {
        let payload: MemberRemoved = event
            .decode()
            .map_err(|_| "could not decode the MemberRemoved payload")?;
        let mut transaction = self.pool.begin().await?;
        let entry = InboxEntry {
            event_id: event.id,
            subscriber: self.name(),
        };
        if !inbox::record(&mut transaction, INBOX, &entry).await? {
            return Ok(());
        }
        let canceled = sqlx::query(
            "UPDATE upload.sessions
             SET state = 'canceled', ended_at = now(), lease_id = NULL, leased_until = NULL
             WHERE user_id = $1 AND company_id = $2
               AND state IN ('open', 'complete', 'claimed')
               AND created_at <= $3 + interval '5 seconds'",
        )
        .bind(payload.user_id)
        .bind(payload.company_id)
        .bind(payload.removed_at)
        .execute(&mut *transaction)
        .await?
        .rows_affected();
        transaction.commit().await?;
        tracing::debug!(event_id = %event.id, canceled, "MemberRemoved handled");
        Ok(())
    }
}

struct UserPurgedSubscriber {
    pool: PgPool,
}

#[async_trait]
impl EventSubscriber for UserPurgedSubscriber {
    fn name(&self) -> &'static str {
        "upload.UserPurged"
    }

    fn event_type(&self) -> &'static str {
        UserPurged::TYPE
    }

    /// Cancels the user's live uploads, whose parts the sweep deletes, and forgets the ended ones
    /// already cleaned. Handling the event again changes nothing.
    async fn handle(&self, event: &EventEnvelope) -> Handled {
        let payload: UserPurged = event
            .decode()
            .map_err(|_| "could not decode the UserPurged payload")?;
        let mut transaction = self.pool.begin().await?;
        sqlx::query(
            "UPDATE upload.sessions
             SET state = 'canceled', ended_at = now(), lease_id = NULL, leased_until = NULL
             WHERE user_id = $1 AND state IN ('open', 'complete', 'claimed')",
        )
        .bind(payload.user_id)
        .execute(&mut *transaction)
        .await?;
        sqlx::query("DELETE FROM upload.sessions WHERE user_id = $1 AND cleaned_at IS NOT NULL")
            .bind(payload.user_id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        tracing::debug!(event_id = %event.id, "UserPurged handled");
        Ok(())
    }
}

struct CompanyPurgedSubscriber {
    pool: PgPool,
    file_storage: Arc<dyn FileStorage>,
}

#[async_trait]
impl EventSubscriber for CompanyPurgedSubscriber {
    fn name(&self) -> &'static str {
        "upload.CompanyPurged"
    }

    fn event_type(&self) -> &'static str {
        CompanyPurged::TYPE
    }

    /// Deletes the objects, then the rows, then once more the objects a request in flight wrote
    /// meanwhile. A failure leaves rows for the next delivery, never objects without rows, and
    /// handling the event again changes nothing.
    async fn handle(&self, event: &EventEnvelope) -> Handled {
        let payload: CompanyPurged = event
            .decode()
            .map_err(|_| "could not decode the CompanyPurged payload")?;
        let folder = format!("upload/{}/", payload.company_id);
        let mut files = self.file_storage.delete_prefix(&folder).await?;
        sqlx::query("DELETE FROM upload.sessions WHERE company_id = $1")
            .bind(payload.company_id)
            .execute(&self.pool)
            .await?;
        files += self.file_storage.delete_prefix(&folder).await?;
        tracing::debug!(event_id = %event.id, files, "CompanyPurged handled");
        Ok(())
    }
}

#[cfg(test)]
mod tests;
