use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, TimeDelta, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::traits::company_export_repository::CompanyExportRepository;
use crate::enterprise::entities::company_export::CompanyExport;
use crate::enterprise::entities::company_export::tests::record;
use crate::enterprise::value_objects::company_export::export_status::ExportStatus;

#[derive(Default)]
pub struct FakeCompanyExportRepository {
    exports: Mutex<Vec<CompanyExport>>,
    actions: Mutex<Vec<ActionPerformed>>,
    events: Mutex<Vec<EventEnvelope>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
    failing_saves: Mutex<HashSet<Uuid>>,
}

fn reaches(export: &CompanyExport, user_id: Uuid) -> bool {
    export.requested_by() == user_id || export.other_downloader_ids().contains(&user_id)
}

impl FakeCompanyExportRepository {
    pub fn with(exports: Vec<CompanyExport>) -> Self {
        Self {
            exports: Mutex::new(exports),
            ..Self::default()
        }
    }

    pub fn all(&self) -> Vec<CompanyExport> {
        self.exports.lock().unwrap().clone()
    }

    pub fn find(&self, id: Uuid) -> Option<CompanyExport> {
        self.all().into_iter().find(|export| export.id() == id)
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.events.lock().unwrap().clone()
    }

    pub fn inbox_has(&self, entry: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .contains(&(entry.event_id, entry.subscriber))
    }

    fn record(&self, entry: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .insert((entry.event_id, entry.subscriber))
    }

    pub fn fail_saves_of(&self, id: Uuid) {
        self.failing_saves.lock().unwrap().insert(id);
    }

    pub fn let_the_waits_pass(&self) {
        let mut exports = self.exports.lock().unwrap();
        for export in exports.iter_mut() {
            let mut record = record(export);
            if record.next_attempt_at.is_some() {
                record.next_attempt_at = Some(Utc::now() - TimeDelta::seconds(1));
            }
            *export = CompanyExport::restore(record).unwrap();
        }
    }

    fn replace(
        &self,
        export: &CompanyExport,
        from: ExportStatus,
        action: Option<&ActionPerformed>,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        if self.failing_saves.lock().unwrap().contains(&export.id()) {
            return Err(RepositoryError::Unexpected("the database is down".into()));
        }
        let mut exports = self.exports.lock().unwrap();
        let saved = exports
            .iter_mut()
            .find(|saved| saved.id() == export.id() && saved.status() == from)
            .ok_or_else(|| RepositoryError::Conflict("company_exports_status".to_string()))?;
        let mut updated = record(export);
        updated.requester_purged_at = saved.requester_purged_at();
        updated.other_downloader_ids = saved.other_downloader_ids().to_vec();
        *saved = CompanyExport::restore(updated)
            .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
        self.actions.lock().unwrap().extend(action.cloned());
        self.events.lock().unwrap().extend_from_slice(events);
        Ok(())
    }
}

#[async_trait]
impl CompanyExportRepository for FakeCompanyExportRepository {
    async fn register(
        &self,
        export: &CompanyExport,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.record(inbox) {
            return Ok(false);
        }
        let mut exports = self.exports.lock().unwrap();
        if exports
            .iter()
            .any(|saved| saved.purge_request_id() == export.purge_request_id())
        {
            return Ok(false);
        }
        exports.push(export.clone());
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        self.record(inbox);
        Ok(())
    }

    async fn list_due_for_build(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<CompanyExport>, RepositoryError> {
        let mut building: Vec<CompanyExport> = self
            .all()
            .into_iter()
            .filter(|export| export.is_due_for_build_at(now))
            .collect();
        building.sort_by_key(|export| (export.created_at(), export.id()));
        Ok(building)
    }

    async fn list_due_for_expiry(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<CompanyExport>, RepositoryError> {
        let mut due: Vec<CompanyExport> = self
            .all()
            .into_iter()
            .filter(|export| export.is_due_for_expiry_at(now))
            .collect();
        due.sort_by_key(|export| (export.expires_at(), export.id()));
        Ok(due)
    }

    async fn list_of_downloader(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CompanyExport>, RepositoryError> {
        let mut exports: Vec<CompanyExport> = self
            .all()
            .into_iter()
            .filter(|export| reaches(export, user_id))
            .collect();
        exports.sort_by_key(|export| std::cmp::Reverse((export.created_at(), export.id())));
        let total = exports.len() as i64;
        Ok(Page {
            items: exports
                .into_iter()
                .skip(page.offset() as usize)
                .take(page.limit() as usize)
                .collect(),
            total,
        })
    }

    async fn find_of_downloader(
        &self,
        user_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CompanyExport>, RepositoryError> {
        Ok(self.find(id).filter(|export| reaches(export, user_id)))
    }

    async fn list_active_of_downloader(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<CompanyExport>, RepositoryError> {
        let mut active: Vec<CompanyExport> = self
            .all()
            .into_iter()
            .filter(|export| reaches(export, user_id) && export.status() != ExportStatus::Expired)
            .collect();
        active.sort_by_key(|export| (export.created_at(), export.id()));
        Ok(active)
    }

    async fn save_ready(
        &self,
        export: &CompanyExport,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        self.replace(export, ExportStatus::Building, Some(action), events)
    }

    async fn save_failure(
        &self,
        export: &CompanyExport,
        action: Option<&ActionPerformed>,
    ) -> Result<(), RepositoryError> {
        self.replace(export, ExportStatus::Building, action, &[])
    }

    async fn save_expired(
        &self,
        export: &CompanyExport,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.replace(export, ExportStatus::Ready, Some(action), &[])
    }

    async fn purge_user(
        &self,
        user_id: Uuid,
        expired: &[Uuid],
        purged_at: DateTime<Utc>,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.record(inbox) {
            return Ok(false);
        }
        let mut exports = self.exports.lock().unwrap();
        for export in exports.iter_mut() {
            export.mark_user_purged(user_id, purged_at);
            if expired.contains(&export.id())
                && export.has_no_downloaders()
                && export.status() == ExportStatus::Ready
            {
                export
                    .expire()
                    .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
            }
        }
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }
}
