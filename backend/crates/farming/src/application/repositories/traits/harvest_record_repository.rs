use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Stored};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::harvest_record::HarvestRecord;

#[derive(Debug, Clone, Default)]
pub struct HarvestRecordFilter {
    pub planting_id: Option<Uuid>,
    pub field_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub property_id: Option<Uuid>,
    pub destination_id: Option<Uuid>,
    pub ticket_code: Option<String>,
    pub harvested_from: Option<NaiveDate>,
    pub harvested_to: Option<NaiveDate>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HarvestTotals {
    pub net_grams: i128,
    pub final_grams: i128,
}

#[async_trait]
pub trait HarvestRecordRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<HarvestRecord>, RepositoryError>;

    /// The newest colheita not removed, other than `except`, with this ticket code, ignoring case
    /// and outer spaces, or linked to this ticket.
    async fn find_by_ticket(
        &self,
        company_id: Uuid,
        ticket_code: &str,
        ticket_id: Option<Uuid>,
        except: Uuid,
    ) -> Result<Option<HarvestRecord>, RepositoryError>;

    /// The colheitas not removed linked to one of these tickets, oldest first.
    async fn linked_to_tickets(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<Vec<HarvestRecord>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &HarvestRecordFilter,
        page: &PageRequest,
    ) -> Result<Page<HarvestRecord>, RepositoryError>;

    async fn totals(
        &self,
        company_id: Uuid,
        planting_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, HarvestTotals>, RepositoryError>;

    async fn in_use(&self, company_id: Uuid, planting_id: Uuid) -> Result<bool, RepositoryError>;

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError>;

    /// Claims the attempt first, when there is one.
    async fn register(
        &self,
        record: &HarvestRecord,
        action: &ActionPerformed,
        attempt: Option<&Attempt>,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        record: &HarvestRecord,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn purge(
        &self,
        record: &HarvestRecord,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
