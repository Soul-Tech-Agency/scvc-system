use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use uuid::Uuid;

use super::FakeParty;
use crate::application::repositories::UserPurgeRequestRepository;
use crate::enterprise::entities::UserPurgeRequest;
use crate::enterprise::value_objects::UserPurgeStatus;

#[async_trait]
impl UserPurgeRequestRepository for FakeParty {
    async fn find_open(&self, user_id: Uuid) -> Result<Option<UserPurgeRequest>, RepositoryError> {
        Ok(self
            .state()
            .purge_requests
            .iter()
            .find(|r| r.user_id() == user_id && r.is_open())
            .cloned())
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<UserPurgeRequest>, RepositoryError> {
        Ok(self.purge_request(id))
    }

    async fn find_due(&self, now: DateTime<Utc>) -> Result<Vec<UserPurgeRequest>, RepositoryError> {
        let mut due: Vec<UserPurgeRequest> = self
            .state()
            .purge_requests
            .iter()
            .filter(|r| r.is_due(now))
            .cloned()
            .collect();
        due.sort_by_key(|r| (r.purge_at(), r.id()));
        due.truncate(100);
        Ok(due)
    }

    async fn register(
        &self,
        request: &UserPurgeRequest,
        replaced: Option<Uuid>,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut state = self.state();
        if let Some(id) = replaced {
            state
                .purge_requests
                .retain(|r| r.id() != id || r.status() != UserPurgeStatus::AwaitingCode);
        }
        if state
            .purge_requests
            .iter()
            .any(|r| r.user_id() == request.user_id() && r.is_open())
        {
            return Err(RepositoryError::Conflict(
                "user_purge_requests_open_user_key".into(),
            ));
        }
        state.purge_requests.push(request.clone());
        state.record(action, events);
        Ok(())
    }

    async fn update(
        &self,
        request: &UserPurgeRequest,
        from: UserPurgeStatus,
        action: &ActionPerformed,
        inbox: Option<&InboxEntry>,
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        if let Some(inbox) = inbox
            && state.inbox.contains(inbox)
        {
            return Ok(false);
        }
        let stored = state
            .purge_requests
            .iter_mut()
            .find(|r| r.id() == request.id() && r.status() == from)
            .ok_or_else(|| RepositoryError::Conflict("user_purge_requests_status".into()))?;
        *stored = request.clone();
        if let Some(inbox) = inbox {
            state.inbox.push(inbox.clone());
        }
        state.record(action, &[]);
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        if state.inbox.contains(inbox) {
            return Ok(false);
        }
        state.inbox.push(inbox.clone());
        Ok(true)
    }
}
