use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::LoginCodePurpose;
use uuid::Uuid;

use crate::application::repositories::traits::login_code_repository::{
    LoginCodeRepository, SendLimit,
};
use crate::enterprise::entities::login_code::{LoginCode, LoginCodeFields};

#[derive(Default)]
pub(crate) struct FakeLoginCodeRepository {
    pub(crate) codes: Mutex<Vec<LoginCode>>,
    pub(crate) actions: Mutex<Vec<ActionPerformed>>,
    pub(crate) events: Mutex<Vec<EventEnvelope>>,
    pub(crate) inbox: Mutex<HashSet<(Uuid, &'static str)>>,
}

impl FakeLoginCodeRepository {
    pub(crate) fn insert(&self, code: LoginCode) {
        self.codes.lock().unwrap().push(code);
    }

    pub(crate) fn all(&self) -> Vec<LoginCode> {
        self.codes.lock().unwrap().clone()
    }

    pub(crate) fn set_times(&self, id: Uuid, created_at: DateTime<Utc>, expires_at: DateTime<Utc>) {
        let mut codes = self.codes.lock().unwrap();
        if let Some(code) = codes.iter_mut().find(|code| code.id() == id) {
            *code = LoginCode::restore(LoginCodeFields {
                id: code.id(),
                user_id: code.user_id(),
                purpose: code.purpose(),
                purge_request_id: code.purge_request_id(),
                channel: code.channel(),
                destination: code.destination().to_string(),
                code_hash: code.code_hash().to_string(),
                attempts: code.attempts(),
                expires_at,
                used_at: code.used_at(),
                created_at,
            })
            .unwrap();
        }
    }

    pub(crate) fn mark_used(&self, id: Uuid, now: DateTime<Utc>) -> bool {
        let mut codes = self.codes.lock().unwrap();
        let Some(code) = codes.iter_mut().find(|code| code.id() == id) else {
            return false;
        };
        if code.used_at().is_some() {
            return false;
        }
        *code = rebuild(code, code.attempts(), Some(now));
        true
    }

    pub(crate) fn remove_user(&self, user_id: Uuid) -> u64 {
        let mut codes = self.codes.lock().unwrap();
        let before = codes.len();
        codes.retain(|code| code.user_id() != user_id);
        (before - codes.len()) as u64
    }

    pub(crate) fn remove_created_before(&self, before: DateTime<Utc>) -> u64 {
        let mut codes = self.codes.lock().unwrap();
        let count = codes.len();
        codes.retain(|code| code.created_at() >= before);
        (count - codes.len()) as u64
    }

    pub(crate) fn record(&self, inbox: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .insert((inbox.event_id, inbox.subscriber))
    }
}

pub(crate) fn rebuild(
    code: &LoginCode,
    attempts: i16,
    used_at: Option<DateTime<Utc>>,
) -> LoginCode {
    LoginCode::restore(LoginCodeFields {
        id: code.id(),
        user_id: code.user_id(),
        purpose: code.purpose(),
        purge_request_id: code.purge_request_id(),
        channel: code.channel(),
        destination: code.destination().to_string(),
        code_hash: code.code_hash().to_string(),
        attempts,
        expires_at: code.expires_at(),
        used_at,
        created_at: code.created_at(),
    })
    .unwrap()
}

#[async_trait]
impl LoginCodeRepository for FakeLoginCodeRepository {
    async fn count_since(
        &self,
        destination: &str,
        since: DateTime<Utc>,
    ) -> Result<i64, RepositoryError> {
        Ok(self
            .codes
            .lock()
            .unwrap()
            .iter()
            .filter(|code| code.destination() == destination && code.created_at() > since)
            .count() as i64)
    }

    async fn find_latest(
        &self,
        user_id: Uuid,
        purpose: LoginCodePurpose,
    ) -> Result<Option<LoginCode>, RepositoryError> {
        Ok(self
            .codes
            .lock()
            .unwrap()
            .iter()
            .filter(|code| code.user_id() == user_id && code.purpose() == purpose)
            .max_by_key(|code| (code.created_at(), code.id()))
            .cloned())
    }

    async fn register(
        &self,
        code: &LoginCode,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        inbox: Option<&InboxEntry>,
        limits: &[SendLimit],
    ) -> Result<bool, RepositoryError> {
        if let Some(inbox) = inbox
            && !self.record(inbox)
        {
            return Ok(false);
        }
        for limit in limits {
            if self.count_since(code.destination(), limit.since).await? >= limit.max {
                return Ok(false);
            }
        }
        self.codes.lock().unwrap().push(code.clone());
        self.actions.lock().unwrap().push(action.clone());
        self.events.lock().unwrap().extend_from_slice(events);
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError> {
        Ok(self.record(inbox))
    }

    async fn add_attempt(&self, id: Uuid) -> Result<bool, RepositoryError> {
        let mut codes = self.codes.lock().unwrap();
        let Some(code) = codes.iter_mut().find(|code| code.id() == id) else {
            return Ok(false);
        };
        if code.used_at().is_some() || code.attempts() >= 5 {
            return Ok(false);
        }
        *code = rebuild(code, code.attempts() + 1, code.used_at());
        Ok(true)
    }

    async fn confirm(
        &self,
        id: Uuid,
        used_at: DateTime<Utc>,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        if !self.mark_used(id, used_at) {
            return Ok(false);
        }
        self.actions.lock().unwrap().push(action.clone());
        self.events.lock().unwrap().extend_from_slice(events);
        Ok(true)
    }
}
