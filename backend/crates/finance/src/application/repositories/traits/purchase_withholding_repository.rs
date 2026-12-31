use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::title::figures_status;
use crate::enterprise::value_objects::competence::{CompetenceSource, PendingReason};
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

/// A month's withheld-tax payable (guia) as every screen reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guide {
    pub title_id: Uuid,
    pub description: String,
    pub tax_name: String,
    pub month: NaiveDate,
    /// Its place among the guides the month shows, 1 the first: the removed ones don't count.
    pub number: i64,
    /// Its earliest installment still open, or its last one when all are settled.
    pub due_on: NaiveDate,
    /// Everything that entered it.
    pub amount: i64,
    pub settled: i64,
    /// The part of `settled` its reversals took: no payment.
    pub reversed: i64,
    /// What left its purchases after a payment and stays on it, as `Reverted`.
    pub difference: i64,
}

impl Guide {
    pub fn paid(&self) -> i64 {
        self.settled - self.reversed
    }

    pub fn open(&self) -> i64 {
        self.amount - self.settled
    }

    pub fn in_force(&self) -> i64 {
        self.amount - self.reversed
    }

    /// As its bill's `title_status`.
    pub fn status(&self) -> &'static str {
        figures_status(self.amount, self.settled, self.reversed)
    }

    pub fn is_overdue(&self, today: NaiveDate) -> bool {
        self.open() > 0 && self.due_on < today
    }
}

/// The guides of the months of a period, of one tax or of all, or only the ones named.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuideFilter {
    pub period: DatePeriod,
    pub tax_id: Option<Uuid>,
    pub title_ids: Option<Vec<Uuid>>,
}

impl GuideFilter {
    pub fn named(title_ids: Vec<Uuid>) -> Self {
        Self {
            title_ids: Some(title_ids),
            ..Self::default()
        }
    }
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
    /// The guide it is on; `None` while its month has none.
    pub guide: Option<Guide>,
    pub competence: NaiveDate,
    pub competence_source: CompetenceSource,
    pub competence_pending: Option<NaiveDate>,
    pub competence_pending_reason: Option<PendingReason>,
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

    /// By month, tax and number.
    async fn guides(
        &self,
        company_id: Uuid,
        filter: &GuideFilter,
    ) -> Result<Vec<Guide>, RepositoryError>;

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
