use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::login_code_repository::FakeLoginCodeRepository;
use super::{Inbox, paginate};
use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::enterprise::entities::login_code::LoginCode;
use crate::enterprise::entities::session::Session;
use crate::enterprise::value_objects::secret::SecretHash;

#[derive(Default)]
pub struct FakeSessionRepository {
    sessions: Mutex<Vec<Session>>,
    login_codes: Arc<FakeLoginCodeRepository>,
    actions: Mutex<Vec<ActionPerformed>>,
    events: Mutex<Vec<EventEnvelope>>,
    inbox: Inbox,
}

impl FakeSessionRepository {
    pub fn new(login_codes: Arc<FakeLoginCodeRepository>) -> Self {
        Self {
            login_codes,
            ..Self::default()
        }
    }

    pub fn with(sessions: Vec<Session>) -> Self {
        Self {
            sessions: Mutex::new(sessions),
            ..Self::default()
        }
    }

    pub fn with_codes(login_codes: Arc<FakeLoginCodeRepository>, sessions: Vec<Session>) -> Self {
        Self {
            sessions: Mutex::new(sessions),
            login_codes,
            ..Self::default()
        }
    }

    pub fn all(&self) -> Vec<Session> {
        self.sessions.lock().unwrap().clone()
    }

    pub fn stored(&self, id: Uuid) -> Option<Session> {
        self.all().into_iter().find(|session| session.id() == id)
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

    pub fn remove_where(&self, condition: impl Fn(&Session) -> bool) -> i64 {
        let mut sessions = self.sessions.lock().unwrap();
        let before = sessions.len();
        sessions.retain(|session| !condition(session));
        (before - sessions.len()) as i64
    }

    fn active(&self, user_id: Uuid, now: DateTime<Utc>) -> Vec<Session> {
        let mut sessions: Vec<Session> = self
            .all()
            .into_iter()
            .filter(|session| session.user_id() == user_id && session.is_active(now))
            .collect();
        sessions.sort_by_key(|session| std::cmp::Reverse((session.created_at(), session.id())));
        sessions
    }

    fn record(&self, action: &ActionPerformed, events: &[EventEnvelope]) {
        self.actions.lock().unwrap().push(action.clone());
        self.events.lock().unwrap().extend_from_slice(events);
    }
}

#[async_trait]
impl SessionRepository for FakeSessionRepository {
    async fn find_active(
        &self,
        user_id: Uuid,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<Session>, RepositoryError> {
        Ok(self
            .active(user_id, now)
            .into_iter()
            .find(|session| session.id() == id))
    }

    async fn list_active(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
        page: &PageRequest,
    ) -> Result<Page<Session>, RepositoryError> {
        Ok(paginate(self.active(user_id, now), page))
    }

    async fn all_active(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Vec<Session>, RepositoryError> {
        Ok(self.active(user_id, now))
    }

    async fn knows_device(
        &self,
        user_id: Uuid,
        device: &SecretHash,
    ) -> Result<bool, RepositoryError> {
        Ok(self
            .all()
            .iter()
            .any(|session| session.user_id() == user_id && session.device_hash() == Some(device)))
    }

    async fn open(
        &self,
        session: &Session,
        used_code: &LoginCode,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        if !self.login_codes.consume(used_code, session.created_at()) {
            return Ok(false);
        }
        self.sessions.lock().unwrap().push(session.clone());
        self.record(action, events);
        Ok(true)
    }

    async fn confirm_contact_change(
        &self,
        used_code: &LoginCode,
        kept: Uuid,
        ended_at: DateTime<Utc>,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        if !self.login_codes.consume(used_code, ended_at) {
            return Ok(false);
        }
        for session in self.sessions.lock().unwrap().iter_mut().filter(|session| {
            session.user_id() == used_code.user_id()
                && session.id() != kept
                && session.ended_at().is_none()
        }) {
            session.end(ended_at);
        }
        self.record(action, events);
        Ok(true)
    }

    async fn save(
        &self,
        session: &Session,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut sessions = self.sessions.lock().unwrap();
        let Some(stored) = sessions
            .iter_mut()
            .find(|stored| stored.id() == session.id() && stored.user_id() == session.user_id())
        else {
            return Err(RepositoryError::Conflict("auth.sessions".to_string()));
        };
        *stored = session.clone();
        drop(sessions);
        self.record(action, &[]);
        Ok(())
    }

    async fn end(
        &self,
        user_id: Uuid,
        ids: &[Uuid],
        ended_at: DateTime<Utc>,
        action: &ActionPerformed,
        inbox: Option<&InboxEntry>,
    ) -> Result<bool, RepositoryError> {
        if let Some(entry) = inbox
            && !self.inbox.record(entry)
        {
            return Ok(false);
        }
        let mut sessions = self.sessions.lock().unwrap();
        let mut ended = 0;
        for session in sessions.iter_mut().filter(|session| {
            session.user_id() == user_id
                && ids.contains(&session.id())
                && session.ended_at().is_none()
        }) {
            session.end(ended_at);
            ended += 1;
        }
        drop(sessions);
        if ended > 0 {
            self.record(action, &[]);
        }
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        self.inbox.record(entry);
        Ok(())
    }
}
