use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::{Channel, Document, Email, Phone};
use uuid::Uuid;

use super::FakeParty;
use crate::application::repositories::UserRepository;
use crate::enterprise::entities::{Company, User};
use crate::enterprise::value_objects::UserPurgeStatus;

#[async_trait]
impl UserRepository for FakeParty {
    async fn exists_email(&self, email: &Email) -> Result<bool, RepositoryError> {
        Ok(self
            .state()
            .users
            .iter()
            .any(|u| u.deleted_at().is_none() && u.email() == email))
    }

    async fn exists_phone(&self, phone: &Phone) -> Result<bool, RepositoryError> {
        Ok(self
            .state()
            .users
            .iter()
            .any(|u| u.deleted_at().is_none() && u.phone() == phone))
    }

    async fn exists_document(&self, document: &Document) -> Result<bool, RepositoryError> {
        Ok(self
            .state()
            .users
            .iter()
            .any(|u| u.deleted_at().is_none() && u.document() == document))
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<User>, RepositoryError> {
        Ok(self.user(id).filter(|u| u.deleted_at().is_none()))
    }

    async fn find_by_id_including_removed(
        &self,
        id: Uuid,
    ) -> Result<Option<User>, RepositoryError> {
        Ok(self.user(id))
    }

    async fn find_unconfirmed_before(
        &self,
        cutoff: DateTime<Utc>,
    ) -> Result<Vec<User>, RepositoryError> {
        Ok(self
            .state()
            .users
            .iter()
            .filter(|u| !u.is_confirmed() && u.created_at() < cutoff)
            .cloned()
            .collect())
    }

    async fn register(
        &self,
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut state = self.state();
        state.users.push(user.clone());
        state.record(action, events);
        Ok(())
    }

    async fn update(&self, user: &User, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut state = self.state();
        if let Some(stored) = state.users.iter_mut().find(|u| u.id() == user.id()) {
            *stored = user.clone();
        }
        state.record(action, &[]);
        Ok(())
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        if state.inbox.contains(inbox) {
            return Ok(false);
        }
        state.inbox.push(inbox.clone());
        Ok(true)
    }

    async fn confirm(
        &self,
        user: &User,
        inbox: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        if state.inbox.contains(inbox) {
            return Ok(false);
        }
        state.inbox.push(inbox.clone());
        if let Some(stored) = state.users.iter_mut().find(|u| u.id() == user.id()) {
            *stored = user.clone();
        }
        state.record(action, &[]);
        Ok(true)
    }

    async fn verify_contact(
        &self,
        user: &User,
        _channel: Channel,
        inbox: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        self.confirm(user, inbox, action).await
    }

    async fn remove(
        &self,
        user: &User,
        companies: &[Company],
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut state = self.state();
        for company in companies {
            if let Some(stored) = state.companies.iter().find(|c| c.id() == company.id())
                && stored.version() != company.version()
            {
                return Err(RepositoryError::Conflict("companies_version".into()));
            }
        }
        for company in companies {
            state.save_company(company)?;
        }
        if let Some(stored) = state.users.iter_mut().find(|u| u.id() == user.id()) {
            *stored = user.clone();
        }
        state.record(action, events);
        Ok(())
    }

    async fn purge(
        &self,
        user: &User,
        companies: &[Company],
        purge_request_id: Uuid,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        if !state
            .purge_requests
            .iter()
            .any(|r| r.id() == purge_request_id && r.status() == UserPurgeStatus::Scheduled)
        {
            return Ok(false);
        }
        for company in companies {
            if let Some(stored) = state.companies.iter().find(|c| c.id() == company.id())
                && stored.version() != company.version()
            {
                return Err(RepositoryError::Conflict("companies_version".into()));
            }
        }
        for company in companies {
            state.save_company(company)?;
        }
        state.users.retain(|u| u.id() != user.id());
        state.purge_requests.retain(|r| r.user_id() != user.id());
        state.record(action, events);
        Ok(true)
    }

    async fn purge_unconfirmed(
        &self,
        user: &User,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        if state.failing_user == Some(user.id()) {
            return Err(RepositoryError::Unexpected("failing user".into()));
        }
        let before = state.users.len();
        state
            .users
            .retain(|u| u.id() != user.id() || u.is_confirmed());
        if state.users.len() == before {
            return Ok(false);
        }
        state.record(action, events);
        Ok(true)
    }
}
