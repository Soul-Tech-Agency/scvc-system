use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
use crate::application::repositories::traits::session_repository::{DataCounts, SessionRepository};
use crate::enterprise::entities::session::Session;

pub(crate) struct FakeSessionRepository {
    pub(crate) codes: Arc<FakeLoginCodeRepository>,
    pub(crate) sessions: Mutex<Vec<Session>>,
    pub(crate) actions: Mutex<Vec<ActionPerformed>>,
    pub(crate) events: Mutex<Vec<EventEnvelope>>,
    pub(crate) inbox: Mutex<HashSet<(Uuid, &'static str)>>,
}

impl FakeSessionRepository {
    pub(crate) fn new(codes: Arc<FakeLoginCodeRepository>) -> Self {
        Self {
            codes,
            sessions: Mutex::default(),
            actions: Mutex::default(),
            events: Mutex::default(),
            inbox: Mutex::default(),
        }
    }

    pub(crate) fn insert(&self, session: Session) {
        self.sessions.lock().unwrap().push(session);
    }

    pub(crate) fn all(&self) -> Vec<Session> {
        self.sessions.lock().unwrap().clone()
    }

    fn record(&self, inbox: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .insert((inbox.event_id, inbox.subscriber))
    }
}

#[async_trait]
impl SessionRepository for FakeSessionRepository {
    async fn register(
        &self,
        session: &Session,
        code_id: Uuid,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError> {
        if !self.codes.mark_used(code_id, session.created_at()) {
            return Ok(false);
        }
        self.sessions.lock().unwrap().push(session.clone());
        self.actions.lock().unwrap().push(action.clone());
        self.events.lock().unwrap().extend_from_slice(events);
        Ok(true)
    }

    async fn find_active(
        &self,
        user_id: Uuid,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<Session>, RepositoryError> {
        Ok(self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .find(|session| {
                session.id() == id && session.user_id() == user_id && session.is_active(now)
            })
            .cloned())
    }

    async fn list_active(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
        page: &PageRequest,
    ) -> Result<Page<Session>, RepositoryError> {
        let mut items: Vec<Session> = self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .filter(|session| session.user_id() == user_id && session.is_active(now))
            .cloned()
            .collect();
        items.sort_by_key(|session| std::cmp::Reverse((session.created_at(), session.id())));
        let total = items.len() as i64;
        let items = items
            .into_iter()
            .skip(page.offset() as usize)
            .take(page.limit() as usize)
            .collect();
        Ok(Page { items, total })
    }

    async fn count_active(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<u64, RepositoryError> {
        Ok(self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .filter(|session| session.user_id() == user_id && session.is_active(now))
            .count() as u64)
    }

    async fn end(
        &self,
        session: &Session,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut sessions = self.sessions.lock().unwrap();
        if let Some(stored) = sessions
            .iter_mut()
            .find(|stored| stored.id() == session.id())
        {
            *stored = session.clone();
        }
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn end_all(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
        action: &ActionPerformed,
        inbox: Option<&InboxEntry>,
    ) -> Result<bool, RepositoryError> {
        if let Some(inbox) = inbox {
            if !self.record(inbox) {
                return Ok(false);
            }
        }
        for session in self.sessions.lock().unwrap().iter_mut() {
            if session.user_id() == user_id && session.is_active(now) {
                session.end(now);
            }
        }
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }

    async fn count_user_data(&self, user_id: Uuid) -> Result<DataCounts, RepositoryError> {
        Ok(DataCounts {
            codes: self
                .codes
                .all()
                .iter()
                .filter(|code| code.user_id() == user_id)
                .count() as u64,
            sessions: self
                .sessions
                .lock()
                .unwrap()
                .iter()
                .filter(|session| session.user_id() == user_id)
                .count() as u64,
        })
    }

    async fn purge_user(
        &self,
        user_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.record(inbox) {
            return Ok(false);
        }
        self.codes.remove_user(user_id);
        self.sessions
            .lock()
            .unwrap()
            .retain(|session| session.user_id() != user_id);
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }

    async fn count_stale(
        &self,
        codes_before: DateTime<Utc>,
        sessions_before: DateTime<Utc>,
    ) -> Result<DataCounts, RepositoryError> {
        Ok(DataCounts {
            codes: self
                .codes
                .all()
                .iter()
                .filter(|code| code.created_at() < codes_before)
                .count() as u64,
            sessions: self
                .sessions
                .lock()
                .unwrap()
                .iter()
                .filter(|session| is_stale(session, sessions_before))
                .count() as u64,
        })
    }

    async fn clean_up(
        &self,
        codes_before: DateTime<Utc>,
        sessions_before: DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<DataCounts, RepositoryError> {
        let codes = self.codes.remove_created_before(codes_before);
        let mut sessions = self.sessions.lock().unwrap();
        let count = sessions.len();
        sessions.retain(|session| !is_stale(session, sessions_before));
        self.actions.lock().unwrap().push(action.clone());
        Ok(DataCounts {
            codes,
            sessions: (count - sessions.len()) as u64,
        })
    }
}

fn is_stale(session: &Session, before: DateTime<Utc>) -> bool {
    session.ended_at().is_some_and(|ended_at| ended_at < before) || session.expires_at() < before
}
