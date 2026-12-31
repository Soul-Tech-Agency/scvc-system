use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::value_objects::competence::{CompetenceSource, PendingReason};
use crate::enterprise::value_objects::installment_status::InstallmentStatus;
use crate::enterprise::value_objects::period::DatePeriod;
use crate::enterprise::value_objects::producer_note::ProducerNote;
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PurchaseWithholdingFilter {
    pub period: DatePeriod,
    pub by_competence: bool,
    pub tax_id: Option<Uuid>,
    pub producer_id: Option<Uuid>,
    pub status: Option<WithholdingStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithheldEntry {
    pub purchase_id: Uuid,
    pub purchased_on: NaiveDate,
    pub producer_id: Uuid,
    pub product_id: Uuid,
    pub gross_value: i64,
    pub tax_id: Uuid,
    pub tax_name: String,
    pub rate: WithholdingRate,
    pub amount: i64,
    pub status: WithholdingStatus,
    pub title_id: Option<Uuid>,
    pub title_status: Option<InstallmentStatus>,
    pub competence: NaiveDate,
    pub competence_source: CompetenceSource,
    pub competence_pending: Option<NaiveDate>,
    pub competence_pending_reason: Option<PendingReason>,
    pub due_on: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithheldTotal {
    pub tax_id: Uuid,
    pub name: String,
    pub amount: i64,
    pub reverted: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithheldPage {
    pub items: Vec<WithheldEntry>,
    pub total: i64,
    pub totals: Vec<WithheldTotal>,
}

/// A month's withheld-tax payable (guia) with purchases whose producer's note isn't linked yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingGuide {
    pub title_id: Uuid,
    pub title_description: String,
    pub month: NaiveDate,
    /// Its earliest installment still open, or its last one when all are settled.
    pub due_on: NaiveDate,
    pub paid: bool,
    /// What it withheld from those purchases.
    pub amount: i64,
    pub purchase_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingPurchase {
    pub purchase_id: Uuid,
    pub producer_id: Uuid,
    pub purchased_on: NaiveDate,
    pub product_id: Uuid,
    pub gross_value: i64,
    pub tax_name: String,
    pub rate: WithholdingRate,
    pub amount: i64,
    pub producer_note: Option<ProducerNote>,
}

#[async_trait]
pub trait PurchaseWithholdingRepository: Send + Sync {
    async fn list(
        &self,
        company_id: Uuid,
        filter: &PurchaseWithholdingFilter,
        page: &PageRequest,
    ) -> Result<WithheldPage, RepositoryError>;

    /// The guides with a tax in force of a live purchase that has no note linked, or the one
    /// asked; the earliest due first.
    async fn guides_waiting_for_note(
        &self,
        company_id: Uuid,
        title_id: Option<Uuid>,
    ) -> Result<Vec<WaitingGuide>, RepositoryError>;

    /// Whether a note is linked to the purchase, whatever its key or date.
    async fn has_note(&self, company_id: Uuid, purchase_id: Uuid) -> Result<bool, RepositoryError>;

    /// The purchases that wait in a guide, the oldest first.
    async fn purchases_waiting_for_note(
        &self,
        company_id: Uuid,
        title_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<WaitingPurchase>, RepositoryError>;
}
