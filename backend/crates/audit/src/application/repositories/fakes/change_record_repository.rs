use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{paginate, within};
use crate::application::repositories::traits::change_record_repository::{
    ChangeRecordFilter, ChangeRecordRepository,
};
use crate::enterprise::entities::change_record::ChangeRecord;
use crate::enterprise::value_objects::purged_subject::PurgedSubject;

#[derive(Default)]
pub struct FakeChangeRecordRepository {
    records: Mutex<Vec<ChangeRecord>>,
    purged: Mutex<Vec<PurgedSubject>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
}

impl FakeChangeRecordRepository {
    pub fn with(records: Vec<ChangeRecord>) -> Self {
        Self {
            records: Mutex::new(records),
            ..Self::default()
        }
    }

    pub fn all(&self) -> Vec<ChangeRecord> {
        self.records.lock().unwrap().clone()
    }

    pub fn inbox_has(&self, entry: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .contains(&(entry.event_id, entry.subscriber))
    }

    pub fn anonymize(&self, subject: &PurgedSubject, at: DateTime<Utc>) -> i64 {
        self.purged.lock().unwrap().push(*subject);
        let mut records = self.records.lock().unwrap();
        let changed = records
            .iter_mut()
            .map(|record| record.apply_purge(subject, at))
            .filter(|changed| *changed)
            .count();
        i64::try_from(changed).unwrap()
    }
}

#[async_trait]
impl ChangeRecordRepository for FakeChangeRecordRepository {
    async fn register(
        &self,
        mut record: ChangeRecord,
        at: DateTime<Utc>,
        inbox: &InboxEntry,
    ) -> Result<Option<ChangeRecord>, RepositoryError> {
        if !self
            .inbox
            .lock()
            .unwrap()
            .insert((inbox.event_id, inbox.subscriber))
        {
            return Ok(None);
        }
        for subject in self.purged.lock().unwrap().iter() {
            record.apply_purge(subject, at);
        }
        self.records.lock().unwrap().push(record.clone());
        Ok(Some(record))
    }

    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ChangeRecord>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .find(|record| record.id() == id && record.company_id() == Some(company_id)))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ChangeRecordFilter,
        page: &PageRequest,
    ) -> Result<Page<ChangeRecord>, RepositoryError> {
        let records = self
            .all()
            .into_iter()
            .filter(|record| record.company_id() == Some(company_id) && matches(filter, record))
            .collect();
        Ok(paginate(
            records,
            |record| (record.occurred_at(), record.id()),
            page,
        ))
    }
}

fn matches(filter: &ChangeRecordFilter, record: &ChangeRecord) -> bool {
    within(&filter.period, record.occurred_at())
        && filter
            .actor_id
            .is_none_or(|actor_id| record.actor_id() == Some(actor_id))
        && filter
            .action
            .as_deref()
            .is_none_or(|action| record.action() == action)
        && filter
            .entity
            .as_deref()
            .is_none_or(|entity| record.entity() == entity)
        && filter
            .entity_id
            .is_none_or(|entity_id| record.entity_id() == entity_id)
        && filter
            .request_id
            .is_none_or(|request_id| record.request_id() == Some(request_id))
        && filter
            .assistant_connection_id
            .is_none_or(|id| record.assistant_connection_id() == Some(id))
        && !(filter.without_documents && record.is_about_a_document())
}
