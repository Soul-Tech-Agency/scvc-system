use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::LoginCodePurpose;
use uuid::Uuid;

use super::Inbox;
use super::login_activity_repository::FakeLoginActivityRepository;
use crate::application::repositories::traits::login_code_repository::{
    Attempt, Issue, LoginCodeRepository,
};
use crate::enterprise::entities::login_code::{
    FAILED_TRY_LIMIT, LimitScope, LoginCode, LoginCodeRecord, MAX_ATTEMPTS, SendLimit,
    capped_per_user,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeTry {
    pub user_id: Uuid,
    pub login_code_id: Uuid,
    pub at: DateTime<Utc>,
}

#[derive(Default)]
pub struct FakeLoginCodeRepository {
    codes: Mutex<Vec<LoginCode>>,
    tries: Mutex<Vec<CodeTry>>,
    actions: Mutex<Vec<ActionPerformed>>,
    events: Mutex<Vec<EventEnvelope>>,
    inbox: Inbox,
    lockout_protection: Option<Arc<FakeLoginActivityRepository>>,
}

impl FakeLoginCodeRepository {
    pub fn with(codes: Vec<LoginCode>) -> Self {
        Self {
            codes: Mutex::new(codes),
            ..Self::default()
        }
    }

    /// With the lock-out protection on, whose tries are kept in `login_activity`.
    pub fn protected_by(mut self, login_activity: Arc<FakeLoginActivityRepository>) -> Self {
        self.lockout_protection = Some(login_activity);
        self
    }

    pub fn all(&self) -> Vec<LoginCode> {
        self.codes.lock().unwrap().clone()
    }

    pub fn stored(&self, id: Uuid) -> Option<LoginCode> {
        self.all().into_iter().find(|code| code.id() == id)
    }

    pub fn tries(&self) -> Vec<CodeTry> {
        self.tries.lock().unwrap().clone()
    }

    pub fn add_failed_tries(&self, user_id: Uuid, count: usize, at: DateTime<Utc>) {
        self.tries
            .lock()
            .unwrap()
            .extend((0..count).map(|_| CodeTry {
                user_id,
                login_code_id: Uuid::now_v7(),
                at,
            }));
    }

    pub fn remove_tries_where(&self, condition: impl Fn(&CodeTry) -> bool) -> i64 {
        let mut tries = self.tries.lock().unwrap();
        let before = tries.len();
        tries.retain(|code_try| !condition(code_try));
        (before - tries.len()) as i64
    }

    fn failed_tries(&self, user_id: Uuid, now: DateTime<Utc>) -> i64 {
        self.tries
            .lock()
            .unwrap()
            .iter()
            .filter(|code_try| {
                code_try.user_id == user_id && code_try.at > now - FAILED_TRY_LIMIT.window
            })
            .count() as i64
    }

    fn at_the_failed_try_cap(&self, user_id: Uuid, now: DateTime<Utc>) -> bool {
        self.lockout_protection.is_none() && self.failed_tries(user_id, now) >= FAILED_TRY_LIMIT.max
    }

    fn capped_purposes(&self) -> &'static [LoginCodePurpose] {
        capped_per_user(self.lockout_protection.is_some())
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
        self.tries
            .lock()
            .unwrap()
            .retain(|code_try| code_try.login_code_id != code.id());
        if let (Some(login_activity), Some(right)) = (&self.lockout_protection, code.counted_try())
        {
            login_activity.remove_where(|row| {
                row.id() == right.id()
                    || (right.clears_account() && row.account_key() == right.account_key())
            });
        }
        true
    }

    pub fn remove_where(&self, condition: impl Fn(&LoginCode) -> bool) -> i64 {
        let mut codes = self.codes.lock().unwrap();
        let before = codes.len();
        codes.retain(|code| !condition(code));
        (before - codes.len()) as i64
    }

    pub fn expire_where(&self, condition: impl Fn(&LoginCode) -> bool, at: DateTime<Utc>) {
        for code in self
            .codes
            .lock()
            .unwrap()
            .iter_mut()
            .filter(|code| condition(code))
        {
            code.expire(at);
        }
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
        if self.at_the_failed_try_cap(code.user_id(), Utc::now()) {
            return Ok(Issue::Limited);
        }
        let capped = self.capped_purposes();
        let limited = limits.iter().any(|limit| {
            let since = code.created_at() - limit.window;
            let sent = codes
                .iter()
                .filter(|stored| {
                    let same = match limit.scope {
                        LimitScope::Destination => stored.destination() == code.destination(),
                        LimitScope::User => {
                            stored.user_id() == code.user_id()
                                && capped.contains(&code.purpose())
                                && capped.contains(&stored.purpose())
                        }
                        LimitScope::SignUps => {
                            code.purpose() == LoginCodePurpose::SignUp
                                && stored.purpose() == LoginCodePurpose::SignUp
                                && stored.channel() == code.channel()
                        }
                        LimitScope::ContactChanges => {
                            code.purpose() == LoginCodePurpose::ContactChange
                                && stored.purpose() == LoginCodePurpose::ContactChange
                        }
                    };
                    same && stored.created_at() > since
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
    ) -> Result<Attempt, RepositoryError> {
        let now = Utc::now();
        let mut codes = self.codes.lock().unwrap();
        if self.at_the_failed_try_cap(code.user_id(), now) {
            return Ok(Attempt::Capped);
        }
        let Some(stored) = codes.iter_mut().find(|stored| stored.id() == code.id()) else {
            return Ok(Attempt::Refused);
        };
        if !stored.take_try(now) {
            return Ok(Attempt::Refused);
        }
        self.tries.lock().unwrap().push(CodeTry {
            user_id: stored.user_id(),
            login_code_id: stored.id(),
            at: now,
        });
        drop(codes);
        self.record(action, &[]);
        Ok(Attempt::Counted)
    }

    async fn capped(&self, user_id: Uuid, limits: &[SendLimit]) -> Result<bool, RepositoryError> {
        let now = Utc::now();
        if self.at_the_failed_try_cap(user_id, now) {
            return Ok(true);
        }
        let capped = self.capped_purposes();
        let codes = self.all();
        Ok(limits
            .iter()
            .filter(|limit| limit.scope == LimitScope::User)
            .any(|limit| {
                codes
                    .iter()
                    .filter(|code| {
                        code.user_id() == user_id
                            && capped.contains(&code.purpose())
                            && code.created_at() > now - limit.window
                    })
                    .count() as i64
                    >= limit.max
            }))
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
