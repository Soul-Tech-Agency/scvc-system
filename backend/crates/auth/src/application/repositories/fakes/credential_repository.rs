use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::Utc;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use super::Inbox;
use super::login_activity_repository::FakeLoginActivityRepository;
use super::login_code_repository::FakeLoginCodeRepository;
use super::session_repository::FakeSessionRepository;
use crate::application::repositories::traits::credential_repository::{
    CredentialCount, CredentialRepository, StaleBefore,
};
use crate::enterprise::entities::login_code::LoginCode;
use crate::enterprise::entities::session::Session;

#[derive(Default)]
pub struct FakeCredentialRepository {
    sessions: Arc<FakeSessionRepository>,
    login_codes: Arc<FakeLoginCodeRepository>,
    login_activity: Arc<FakeLoginActivityRepository>,
    actions: Mutex<Vec<ActionPerformed>>,
    inbox: Inbox,
}

fn stale_code(code: &LoginCode, before: &StaleBefore) -> bool {
    code.created_at() < before.login_codes
}

fn stale_session(session: &Session, before: &StaleBefore) -> bool {
    session
        .ended_at()
        .is_some_and(|ended_at| ended_at < before.sessions)
        || session.expires_at() < before.sessions
}

impl FakeCredentialRepository {
    pub fn new(
        sessions: Arc<FakeSessionRepository>,
        login_codes: Arc<FakeLoginCodeRepository>,
    ) -> Self {
        Self {
            sessions,
            login_codes,
            ..Self::default()
        }
    }

    pub fn with_activity(mut self, login_activity: Arc<FakeLoginActivityRepository>) -> Self {
        self.login_activity = login_activity;
        self
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn inbox_contains(&self, entry: &InboxEntry) -> bool {
        self.inbox.contains(entry)
    }
}

#[async_trait]
impl CredentialRepository for FakeCredentialRepository {
    async fn count_of_user(&self, user_id: Uuid) -> Result<CredentialCount, RepositoryError> {
        Ok(CredentialCount {
            sessions: self
                .sessions
                .all()
                .iter()
                .filter(|session| session.user_id() == user_id)
                .count() as i64,
            login_codes: self
                .login_codes
                .all()
                .iter()
                .filter(|code| code.user_id() == user_id)
                .count() as i64,
            login_code_attempts: self
                .login_codes
                .tries()
                .iter()
                .filter(|code_try| code_try.user_id == user_id)
                .count() as i64,
            login_activity: self
                .login_activity
                .all()
                .iter()
                .filter(|activity| activity.user_id() == Some(user_id))
                .count() as i64,
            login_notices: self
                .login_activity
                .notices()
                .iter()
                .filter(|notice| notice.user_id == user_id)
                .count() as i64,
        })
    }

    async fn purge_user(
        &self,
        user_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.inbox.record(inbox) {
            return Ok(false);
        }
        self.sessions
            .remove_where(|session| session.user_id() == user_id);
        self.login_codes
            .expire_where(|code| code.user_id() == user_id, Utc::now());
        self.login_codes
            .remove_tries_where(|code_try| code_try.user_id == user_id);
        self.login_activity
            .remove_where(|activity| activity.user_id() == Some(user_id));
        self.login_activity
            .remove_notices_where(|notice| notice.user_id == user_id);
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }

    async fn count_stale(&self, before: &StaleBefore) -> Result<CredentialCount, RepositoryError> {
        Ok(CredentialCount {
            sessions: self
                .sessions
                .all()
                .iter()
                .filter(|session| stale_session(session, before))
                .count() as i64,
            login_codes: self
                .login_codes
                .all()
                .iter()
                .filter(|code| stale_code(code, before))
                .count() as i64,
            login_code_attempts: self
                .login_codes
                .tries()
                .iter()
                .filter(|code_try| code_try.at < before.login_code_attempts)
                .count() as i64,
            login_activity: self
                .login_activity
                .all()
                .iter()
                .filter(|activity| activity.occurred_at() < before.login_activity)
                .count() as i64,
            login_notices: self
                .login_activity
                .notices()
                .iter()
                .filter(|notice| notice.notified_at < before.login_activity)
                .count() as i64,
        })
    }

    async fn clean_up(
        &self,
        before: &StaleBefore,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.sessions
            .remove_where(|session| stale_session(session, before));
        self.login_codes
            .remove_where(|code| stale_code(code, before));
        self.login_codes
            .remove_tries_where(|code_try| code_try.at < before.login_code_attempts);
        self.login_activity
            .remove_where(|activity| activity.occurred_at() < before.login_activity);
        self.login_activity
            .remove_notices_where(|notice| notice.notified_at < before.login_activity);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        self.inbox.record(entry);
        Ok(())
    }
}
