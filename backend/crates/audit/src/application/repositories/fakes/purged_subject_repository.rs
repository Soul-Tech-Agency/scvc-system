use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use super::change_record_repository::FakeChangeRecordRepository;
use super::request_record_repository::FakeRequestRecordRepository;
use crate::application::repositories::traits::purged_subject_repository::{
    AnonymizationAction, AnonymizedCounts, PurgedSubjectRepository,
};
use crate::enterprise::value_objects::purged_subject::PurgedSubject;

pub struct FakePurgedSubjectRepository {
    requests: Arc<FakeRequestRecordRepository>,
    changes: Arc<FakeChangeRecordRepository>,
    subjects: Mutex<HashMap<Uuid, PurgedSubject>>,
    actions: Mutex<Vec<ActionPerformed>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
}

impl FakePurgedSubjectRepository {
    pub fn new(
        requests: Arc<FakeRequestRecordRepository>,
        changes: Arc<FakeChangeRecordRepository>,
    ) -> Self {
        Self {
            requests,
            changes,
            subjects: Mutex::default(),
            actions: Mutex::default(),
            inbox: Mutex::default(),
        }
    }

    pub fn subjects(&self) -> Vec<PurgedSubject> {
        self.subjects.lock().unwrap().values().copied().collect()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn inbox_has(&self, entry: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .contains(&(entry.event_id, entry.subscriber))
    }
}

#[async_trait]
impl PurgedSubjectRepository for FakePurgedSubjectRepository {
    async fn anonymize(
        &self,
        subject: &PurgedSubject,
        at: DateTime<Utc>,
        action: &AnonymizationAction<'_>,
        inbox: &InboxEntry,
    ) -> Result<Option<AnonymizedCounts>, RepositoryError> {
        if !self
            .inbox
            .lock()
            .unwrap()
            .insert((inbox.event_id, inbox.subscriber))
        {
            return Ok(None);
        }
        let subject = *self
            .subjects
            .lock()
            .unwrap()
            .entry(subject.subject_id())
            .or_insert(*subject);

        let counts = AnonymizedCounts {
            request_records: self.requests.anonymize(&subject, at),
            change_records: self.changes.anonymize(&subject, at),
        };
        self.actions.lock().unwrap().push(action(&subject, &counts));
        Ok(Some(counts))
    }
}
