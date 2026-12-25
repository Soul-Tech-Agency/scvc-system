use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::{Attempt, Stored};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::application::Application;
use crate::enterprise::value_objects::stock_status::StockStatus;

#[derive(Debug, Clone, Default)]
pub struct ApplicationFilter {
    pub planting_id: Option<Uuid>,
    pub field_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub property_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub stock_status: Option<StockStatus>,
    pub started_from: Option<NaiveDate>,
    pub started_to: Option<NaiveDate>,
}

#[async_trait]
pub trait ApplicationRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Application>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ApplicationFilter,
        page: &PageRequest,
    ) -> Result<Page<Application>, RepositoryError>;

    async fn posted(
        &self,
        company_id: Uuid,
        planting_ids: &[Uuid],
    ) -> Result<Vec<Application>, RepositoryError>;

    async fn in_use(&self, company_id: Uuid, planting_id: Uuid) -> Result<bool, RepositoryError>;

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError>;

    /// Claims the attempt first, when there is one.
    async fn register(
        &self,
        application: &Application,
        action: &ActionPerformed,
        events: &[EventEnvelope],
        attempt: Option<&Attempt>,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        application: &Application,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError>;

    async fn apply(
        &self,
        application: &Application,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError>;
}
