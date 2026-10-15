use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::LoginCodePurpose;
use uuid::Uuid;

use super::Inbox;
use crate::application::repositories::traits::login_code_repository::{Issue, LoginCodeRepository};
use crate::enterprise::entities::login_code::{
    LoginCode, LoginCodeRecord, MAX_ATTEMPTS, SendLimit,
};

#[derive(Default)]
pub struct FakeLoginCodeRepository {
    codes: Mutex<Vec<LoginCode>>,
    actions: Mutex<Vec<ActionPerformed>>,
    events: Mutex<Vec<EventEnvelope>>,
    inbox: Inbox,
}

impl FakeLoginCodeRepository {
    pub fn with(codes: Vec<LoginCode>) -> Self {
        Self {
            codes: Mutex::new(codes),
            ..Self::default()
        }
    }

    pub fn all(&self) -> Vec<LoginCode> {
        self.codes.lock().unwrap().clone()
    }

    pub fn stored(&self, id: Uuid) -> Option<LoginCode> {
        self.all().into_iter().find(|code| code.id() == id)
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.events.lock().unwrap().clone()
    }

    pub fn inbox_contains(&self, entry: &InboxEntry) -> bool {
        self.inbox.contains(entry)
    }

    pub fn consume(&self, code: &LoginCode, now: DateTime<Utc>) -> bool {
        let mut codes = self.codes.lock().unwrap();
        let Some(stored) = codes.iter_mut().find(|stored| {
            stored.id() == code.id()
                && stored.used_at().is_none()
                && stored.attempts() <= MAX_ATTEMPTS
                && now < stored.expires_at()
        }) else {
            return false;
        };
        let record = LoginCodeRecord {
            id: stored.id(),
            user_id: stored.user_id(),
            purpose: stored.purpose(),
            purge_request_id: stored.purge_request_id(),
            channel: stored.channel(),
            destination: stored.destination().to_string(),
            code_hash: stored.code_hash().to_string(),
            attempts: stored.attempts(),
            expires_at: stored.expires_at(),
            used_at: code.used_at().or(Some(now)),
            created_at: stored.created_at(),
        };
        let Ok(used) = LoginCode::restore(record) else {
            return false;
        };
        *stored = used;
        true
    }

    pub fn remove_where(&self, condition: impl Fn(&LoginCode) -> bool) -> i64 {
        let mut codes = self.codes.lock().unwrap();
        let before = codes.len();
        codes.retain(|code| !condition(code));
        (before - codes.len()) as i64
    }

    fn record(&self, action: &ActionPerformed, events: &[EventEnvelope]) {
        self.actions.lock().unwrap().push(action.clone());
        self.events.lock().unwrap().extend_from_slice(events);
    }
}

#[async_trait]
impl LoginCodeRepository for FakeLoginCodeRepository {
    async fn latest(
        &self,
        user_id: Uuid,
        purposes: &[LoginCodePurpose],
    ) -> Result<Vec<LoginCode>, RepositoryError> {
        let codes = self.all();
        Ok(purposes
            .iter()
            .filter_map(|purpose| {
                codes
                    .iter()
                    .filter(|code| code.user_id() == user_id && code.purpose() == *purpose)
                    .max_by_key(|code| (code.created_at(), code.id()))
                    .cloned()
            })
            .collect())
    }

    async fn latest_of_purge_request(
        &self,
        user_id: Uuid,
        purge_request_id: Uuid,
    ) -> Result<Option<LoginCode>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .filter(|code| {
                code.user_id() == user_id
                    && code.purpose() == LoginCodePurpose::CompanyPurge
                    && code.purge_request_id() == Some(purge_request_id)
            })
            .max_by_key(|code| (code.created_at(), code.id())))
    }

    async fn issue(
        &self,
        code: &LoginCode,
        limits: &[SendLimit],
        action: &ActionPerformed,
        events: &[EventEnvelope],
        inbox: Option<&InboxEntry>,
    ) -> Result<Issue, RepositoryError> {
        if let Some(entry) = inbox
            && !self.inbox.record(entry)
        {
            return Ok(Issue::AlreadyProcessed);
        }

        let mut codes = self.codes.lock().unwrap();
        let limited = limits.iter().any(|limit| {
            let since = code.created_at() - limit.window;
            let sent = codes
                .iter()
                .filter(|stored| {
                    stored.destination() == code.destination() && stored.created_at() > since
                })
                .count() as i64;
            sent >= limit.max
        });
        if limited {
            return Ok(Issue::Limited);
        }
        if codes.iter().any(|stored| stored.id() == code.id()) {
            return Err(RepositoryError::Conflict("auth.login_codes".to_string()));
        }
        codes.push(code.clone());
        drop(codes);
        self.record(action, events);
        Ok(Issue::Issued)
    }

    async fn record_attempt(
        &self,
        code: &LoginCode,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut codes = self.codes.lock().unwrap();
        let Some(stored) = codes.iter_mut().find(|stored| stored.id() == code.id()) else {
            return Ok(false);
        };
        if !stored.take_try(Utc::now()) {
            return Ok(false);
        }
        drop(codes);
        self.record(action, &[]);
        Ok(true)
    }

    async fn confirm(
        &self,
        used_code: &LoginCode,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        let Some(used_at) = used_code.used_at() else {
            return Ok(false);
        };
        if !self.consume(used_code, used_at) {
            return Ok(false);
        }
        self.record(action, events);
        Ok(true)
    }
}
