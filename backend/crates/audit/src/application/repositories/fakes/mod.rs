use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::traits::change_record_repository::{
    AnonymizedBatch, ChangeRecordFilter, ChangeRecordRepository,
};
use super::traits::partition_repository::{PartitionRepository, PartitionedTable};
use super::traits::purged_subject_repository::{GroupedSubject, PurgedSubjectRepository};
use super::traits::request_record_repository::{RequestRecordFilter, RequestRecordRepository};
use super::traits::{LateCheck, RegisterOutcome};
use crate::enterprise::entities::change_record::tests::change_fields_of;
use crate::enterprise::entities::request_record::tests::request_fields_of;
use crate::enterprise::entities::{
    ChangeRecord, ChangeRecordFields, PurgedSubject, RequestRecord, RequestRecordFields,
    anonymized_month,
};
use crate::enterprise::value_objects::{ActorKind, SubjectKind};

#[derive(Default)]
pub(crate) struct FakeState {
    pub(crate) requests: Vec<RequestRecord>,
    pub(crate) changes: Vec<ChangeRecord>,
    pub(crate) purged: Vec<PurgedSubject>,
    pub(crate) grouped: Vec<GroupedSubject>,
    pub(crate) inbox: HashSet<(Uuid, &'static str)>,
    pub(crate) actions: Vec<ActionPerformed>,
    pub(crate) partitions: Vec<String>,
    pub(crate) stale: u32,
    pub(crate) purge_between_check_and_insert: Option<PurgedSubject>,
    pub(crate) stuck: HashSet<Uuid>,
}

#[derive(Default)]
pub(crate) struct FakeAudit {
    state: Mutex<FakeState>,
}

impl FakeAudit {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap()
    }

    fn check(state: &mut FakeState, check: LateCheck<'_>) -> bool {
        if let Some(subject) = state.purge_between_check_and_insert.take() {
            state.purged.push(subject);
        }
        if state.stale > 0 {
            state.stale -= 1;
            return false;
        }
        let purged = state
            .purged
            .iter()
            .filter(|subject| check.ids.contains(&subject.subject_id()))
            .count();
        purged == check.purged
    }
}

fn reaches(record: &ChangeRecord, company_id: Uuid) -> bool {
    record.company_id() == Some(company_id) || record.other_company_id() == Some(company_id)
}

fn page<T: Clone>(mut items: Vec<T>, page: &PageRequest) -> Page<T> {
    let total = items.len() as i64;
    let offset = usize::try_from(page.offset()).unwrap();
    let limit = usize::try_from(page.limit()).unwrap();
    items = items.into_iter().skip(offset).take(limit).collect();
    Page { items, total }
}

#[async_trait]
impl RequestRecordRepository for FakeAudit {
    async fn register(
        &self,
        record: &RequestRecord,
        check: LateCheck<'_>,
    ) -> Result<RegisterOutcome, RepositoryError> {
        let mut state = self.state();
        if !Self::check(&mut state, check) {
            return Ok(RegisterOutcome::Stale);
        }
        if state.requests.iter().any(|stored| {
            stored.id() == record.id() && stored.occurred_at() == record.occurred_at()
        }) {
            return Ok(RegisterOutcome::Duplicate);
        }
        state.requests.push(record.clone());
        Ok(RegisterOutcome::Inserted)
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<RequestRecord>, RepositoryError> {
        Ok(self
            .state()
            .requests
            .iter()
            .find(|record| record.id() == id && record.company_id() == Some(company_id))
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &RequestRecordFilter,
        page_request: &PageRequest,
    ) -> Result<Page<RequestRecord>, RepositoryError> {
        let mut items: Vec<RequestRecord> = self
            .state()
            .requests
            .iter()
            .filter(|record| record.company_id() == Some(company_id))
            .filter(|record| filter.from.is_none_or(|from| record.occurred_at() >= from))
            .filter(|record| filter.to.is_none_or(|to| record.occurred_at() < to))
            .filter(|record| {
                filter
                    .actor_id
                    .is_none_or(|id| record.actor_id() == Some(id))
            })
            .filter(|record| {
                filter
                    .route
                    .as_deref()
                    .is_none_or(|route| record.route() == route)
            })
            .filter(|record| {
                filter
                    .method
                    .as_deref()
                    .is_none_or(|method| record.method() == method)
            })
            .filter(|record| filter.status.is_none_or(|status| record.status() == status))
            .filter(|record| filter.request_id.is_none_or(|id| record.request_id() == id))
            .cloned()
            .collect();
        items.sort_by_key(|record| std::cmp::Reverse((record.occurred_at(), record.id())));
        Ok(page(items, page_request))
    }

    async fn anonymizable(
        &self,
        subject_id: Uuid,
        limit: i64,
    ) -> Result<Vec<RequestRecord>, RepositoryError> {
        Ok(self
            .state()
            .requests
            .iter()
            .filter(|record| record.actor_id() == Some(subject_id))
            .take(usize::try_from(limit).unwrap())
            .cloned()
            .collect())
    }

    async fn save_anonymized(
        &self,
        _subject: &PurgedSubject,
        records: &[RequestRecord],
    ) -> Result<u64, RepositoryError> {
        Ok(self.replace_requests(records))
    }

    async fn sign_in_requests(
        &self,
        user_id: Uuid,
        limit: i64,
    ) -> Result<Vec<RequestRecord>, RepositoryError> {
        let state = self.state();
        let request_ids: HashSet<Uuid> = state
            .changes
            .iter()
            .filter(|record| record.subject_ids().contains(&user_id))
            .filter_map(ChangeRecord::request_id)
            .collect();
        Ok(state
            .requests
            .iter()
            .filter(|record| record.actor_kind() == ActorKind::Anonymous)
            .filter(|record| record.ip().is_some() || record.user_agent().is_some())
            .filter(|record| request_ids.contains(&record.request_id()))
            .take(usize::try_from(limit).unwrap())
            .cloned()
            .collect())
    }

    async fn save_cleared(&self, records: &[RequestRecord]) -> Result<u64, RepositoryError> {
        Ok(self.replace_requests(records))
    }

    async fn truncate_anonymized_at(&self, limit: i64) -> Result<u64, RepositoryError> {
        let mut state = self.state();
        let mut saved = 0;
        for record in state.requests.iter_mut() {
            let Some(at) = record.anonymized_at() else {
                continue;
            };
            if at == anonymized_month(at) || saved == limit as u64 {
                continue;
            }
            *record = RequestRecord::restore(RequestRecordFields {
                anonymized_at: Some(anonymized_month(at)),
                ..request_fields_of(record)
            })
            .unwrap();
            saved += 1;
        }
        Ok(saved)
    }
}

impl FakeAudit {
    fn replace_requests(&self, records: &[RequestRecord]) -> u64 {
        let mut state = self.state();
        let mut saved = 0;
        for record in records {
            if state.stuck.contains(&record.id()) {
                continue;
            }
            if let Some(stored) = state
                .requests
                .iter_mut()
                .find(|stored| stored.id() == record.id())
            {
                *stored = record.clone();
                saved += 1;
            }
        }
        saved
    }
}

#[async_trait]
impl ChangeRecordRepository for FakeAudit {
    async fn register(
        &self,
        record: &ChangeRecord,
        check: LateCheck<'_>,
    ) -> Result<RegisterOutcome, RepositoryError> {
        let mut state = self.state();
        if !Self::check(&mut state, check) {
            return Ok(RegisterOutcome::Stale);
        }
        if state.changes.iter().any(|stored| {
            stored.id() == record.id() && stored.occurred_at() == record.occurred_at()
        }) {
            return Ok(RegisterOutcome::Duplicate);
        }
        state.changes.push(record.clone());
        Ok(RegisterOutcome::Inserted)
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ChangeRecord>, RepositoryError> {
        Ok(self
            .state()
            .changes
            .iter()
            .find(|record| record.id() == id && reaches(record, company_id))
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ChangeRecordFilter,
        page_request: &PageRequest,
    ) -> Result<Page<ChangeRecord>, RepositoryError> {
        let mut items: Vec<ChangeRecord> = self
            .state()
            .changes
            .iter()
            .filter(|record| reaches(record, company_id))
            .filter(|record| filter.from.is_none_or(|from| record.occurred_at() >= from))
            .filter(|record| filter.to.is_none_or(|to| record.occurred_at() < to))
            .filter(|record| {
                filter
                    .actor_id
                    .is_none_or(|id| record.actor_id() == Some(id))
            })
            .filter(|record| {
                filter
                    .action
                    .as_deref()
                    .is_none_or(|action| record.action() == action)
            })
            .filter(|record| {
                filter
                    .entity
                    .as_deref()
                    .is_none_or(|entity| record.entity() == entity)
            })
            .filter(|record| filter.entity_id.is_none_or(|id| record.entity_id() == id))
            .filter(|record| {
                filter
                    .request_id
                    .is_none_or(|id| record.request_id() == Some(id))
            })
            .cloned()
            .collect();
        items.sort_by_key(|record| std::cmp::Reverse((record.occurred_at(), record.id())));
        Ok(page(items, page_request))
    }

    async fn anonymize_batch(
        &self,
        subject: &PurgedSubject,
        limit: i64,
        now: DateTime<Utc>,
    ) -> Result<AnonymizedBatch, RepositoryError> {
        let mut state = self.state();
        let stuck = state.stuck.clone();
        let id = subject.subject_id();
        let mut batch = AnonymizedBatch::default();
        for record in state
            .changes
            .iter_mut()
            .filter(|record| {
                record.subject_ids().contains(&id)
                    || (subject.kind() == SubjectKind::User && record.actor_id() == Some(id))
            })
            .take(usize::try_from(limit).unwrap())
        {
            batch.found += 1;
            if stuck.contains(&record.id()) {
                continue;
            }
            if record.anonymize(subject, Uuid::new_v4(), now) {
                batch.saved += 1;
            }
        }
        Ok(batch)
    }

    async fn truncate_anonymized_at(&self, limit: i64) -> Result<u64, RepositoryError> {
        let mut state = self.state();
        let mut saved = 0;
        for record in state.changes.iter_mut() {
            let Some(at) = record.anonymized_at() else {
                continue;
            };
            if at == anonymized_month(at) || saved == limit as u64 {
                continue;
            }
            *record = ChangeRecord::restore(ChangeRecordFields {
                anonymized_at: Some(anonymized_month(at)),
                ..change_fields_of(record)
            })
            .unwrap();
            saved += 1;
        }
        Ok(saved)
    }
}

#[async_trait]
impl PurgedSubjectRepository for FakeAudit {
    async fn find(&self, ids: &[Uuid]) -> Result<Vec<PurgedSubject>, RepositoryError> {
        Ok(self
            .state()
            .purged
            .iter()
            .filter(|subject| ids.contains(&subject.subject_id()))
            .cloned()
            .collect())
    }

    async fn record(&self, subject: &PurgedSubject) -> Result<PurgedSubject, RepositoryError> {
        let mut state = self.state();
        if let Some(stored) = state
            .purged
            .iter()
            .find(|stored| stored.subject_id() == subject.subject_id())
        {
            return Ok(stored.clone());
        }
        state.purged.push(subject.clone());
        Ok(subject.clone())
    }

    async fn processed(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError> {
        Ok(self
            .state()
            .inbox
            .contains(&(inbox.event_id, inbox.subscriber)))
    }

    async fn finish(
        &self,
        inbox: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        if !state.inbox.insert((inbox.event_id, inbox.subscriber)) {
            return Ok(false);
        }
        state.actions.push(action.clone());
        Ok(true)
    }

    async fn grouped(
        &self,
        after: Option<&GroupedSubject>,
        limit: i64,
    ) -> Result<Vec<GroupedSubject>, RepositoryError> {
        let mut grouped: Vec<GroupedSubject> = self
            .state()
            .grouped
            .iter()
            .filter(|group| {
                after.is_none_or(|after| {
                    (group.purged_at, &group.subject_hash) > (after.purged_at, &after.subject_hash)
                })
            })
            .cloned()
            .collect();
        grouped.sort_by(|a, b| (a.purged_at, &a.subject_hash).cmp(&(b.purged_at, &b.subject_hash)));
        grouped.truncate(usize::try_from(limit).unwrap());
        Ok(grouped)
    }

    async fn ungroup(
        &self,
        subject: &GroupedSubject,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        let before = state.grouped.len();
        state.grouped.retain(|stored| stored != subject);
        if state.grouped.len() == before {
            return Ok(false);
        }
        state.actions.push(action.clone());
        Ok(true)
    }

    async fn record_action(&self, action: &ActionPerformed) -> Result<(), RepositoryError> {
        self.state().actions.push(action.clone());
        Ok(())
    }
}

#[async_trait]
impl PartitionRepository for FakeAudit {
    async fn existing(&self) -> Result<Vec<String>, RepositoryError> {
        Ok(self.state().partitions.clone())
    }

    async fn create(
        &self,
        table: PartitionedTable,
        month: NaiveDate,
    ) -> Result<(), RepositoryError> {
        let name = table.partition_name(month);
        let mut state = self.state();
        if !state.partitions.contains(&name) {
            state.partitions.push(name);
        }
        Ok(())
    }
}
