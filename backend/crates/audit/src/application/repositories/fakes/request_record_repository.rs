use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{paginate, within};
use crate::application::repositories::traits::request_record_repository::{
    RequestRecordFilter, RequestRecordRepository,
};
use crate::enterprise::entities::request_record::RequestRecord;
use crate::enterprise::value_objects::purged_subject::PurgedSubject;

#[derive(Default)]
pub struct FakeRequestRecordRepository {
    records: Mutex<Vec<RequestRecord>>,
    purged: Mutex<Vec<PurgedSubject>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
}

impl FakeRequestRecordRepository {
    pub fn with(records: Vec<RequestRecord>) -> Self {
        Self {
            records: Mutex::new(records),
            ..Self::default()
        }
    }

    pub fn all(&self) -> Vec<RequestRecord> {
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
impl RequestRecordRepository for FakeRequestRecordRepository {
    async fn register(
        &self,
        mut record: RequestRecord,
        at: DateTime<Utc>,
        inbox: &InboxEntry,
    ) -> Result<Option<RequestRecord>, RepositoryError> {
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
    ) -> Result<Option<RequestRecord>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .find(|record| record.id() == id && record.company_id() == Some(company_id)))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &RequestRecordFilter,
        page: &PageRequest,
    ) -> Result<Page<RequestRecord>, RepositoryError> {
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

fn matches(filter: &RequestRecordFilter, record: &RequestRecord) -> bool {
    within(&filter.period, record.occurred_at())
        && filter
            .actor_id
            .is_none_or(|actor_id| record.actor_id() == Some(actor_id))
        && filter
            .route
            .as_deref()
            .is_none_or(|route| record.route() == route)
        && filter
            .method
            .as_deref()
            .is_none_or(|method| record.method() == method)
        && filter.status.is_none_or(|status| record.status() == status)
        && filter
            .assistant_connection_id
            .is_none_or(|id| record.assistant_connection_id() == Some(id))
        && !(filter.without_documents && record.is_about_a_document())
}
