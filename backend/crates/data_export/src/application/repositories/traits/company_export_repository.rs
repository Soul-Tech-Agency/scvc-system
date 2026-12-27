use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::company_export::CompanyExport;

#[async_trait]
pub trait CompanyExportRepository: Send + Sync {
    async fn register(
        &self,
        export: &CompanyExport,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;

    async fn list_due_for_build(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<CompanyExport>, RepositoryError>;

    async fn list_due_for_expiry(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<CompanyExport>, RepositoryError>;

    async fn list_of_downloader(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CompanyExport>, RepositoryError>;

    async fn find_of_downloader(
        &self,
        user_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CompanyExport>, RepositoryError>;

    async fn list_active_of_downloader(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<CompanyExport>, RepositoryError>;

    async fn save_ready(
        &self,
        export: &CompanyExport,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;

    async fn save_failure(
        &self,
        export: &CompanyExport,
        action: Option<&ActionPerformed>,
    ) -> Result<(), RepositoryError>;

    async fn save_expired(
        &self,
        export: &CompanyExport,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn purge_user(
        &self,
        user_id: Uuid,
        expired: &[Uuid],
        purged_at: DateTime<Utc>,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;
}
