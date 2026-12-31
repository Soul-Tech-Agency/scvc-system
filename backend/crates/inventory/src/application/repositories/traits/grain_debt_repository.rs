use std::collections::HashSet;

use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::idempotency::{Attempt, Stored};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::movement_repository::{ClosedMonth, NegativeBalance, RecordMovements, Shortfall};
use crate::enterprise::entities::grain_debt_action::GrainDebtAction;
use crate::enterprise::entities::movement::Movement;
use crate::enterprise::value_objects::grain_debt_action_kind::GrainDebtActionKind;
use crate::enterprise::value_objects::period::Period;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenDebt {
    pub product_id: Uuid,
    pub owner_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub open_quantity: i64,
}

/// A partner's balance above zero, which may pay a debt of the same product in another harvest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartnerBalance {
    pub product_id: Uuid,
    pub owner_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OpenDebtFilter {
    pub product_id: Option<Uuid>,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProductDebtTotals {
    pub product_id: Uuid,
    pub open_quantity: i64,
    pub system_total_quantity: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GrainDebtHistoryFilter {
    pub period: Period,
    pub product_id: Option<Uuid>,
    pub owner_id: Option<Uuid>,
    pub kind: Option<GrainDebtActionKind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChargeOutcome {
    /// The movement, and the company's own balance it left below zero, if any.
    Charged(Box<Movement>, Option<Box<NegativeBalance>>),
    DebtNotFound,
    DebtChanged,
    DebtExceeded {
        open_quantity: i64,
    },
    Residue,
    InsufficientStock(Shortfall),
    Overflow(usize),
    Unavailable(&'static str),
    PeriodClosed(ClosedMonth),
}

/// The audit record of the waivers that lost their typed reasons, from how many they were.
pub type RecordForgotten<'a> = &'a (dyn Fn(u64) -> ActionPerformed + Send + Sync);

#[async_trait]
pub trait GrainDebtRepository: Send + Sync {
    async fn open_debts(
        &self,
        company_id: Uuid,
        filter: &OpenDebtFilter,
    ) -> Result<Vec<OpenDebt>, RepositoryError>;

    async fn residue_product_ids(
        &self,
        company_id: Uuid,
        product_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError>;

    async fn totals(&self, company_id: Uuid) -> Result<Vec<ProductDebtTotals>, RepositoryError>;

    async fn history(
        &self,
        company_id: Uuid,
        filter: &GrainDebtHistoryFilter,
        page: &PageRequest,
    ) -> Result<Page<GrainDebtAction>, RepositoryError>;

    /// Moves the company's own stock to the debt: a charge or a "Não cobrar". A residue product is
    /// never charged, and is let go only while the company has it in stock.
    async fn charge(
        &self,
        action: &GrainDebtAction,
        movement: &Movement,
        expected_open_quantity: i64,
        attempt: Option<&Attempt>,
        records: RecordMovements<'_>,
    ) -> Result<ChargeOutcome, RepositoryError>;

    /// The balances above zero of these partners.
    async fn positive_balances(
        &self,
        company_id: Uuid,
        owner_ids: &[Uuid],
    ) -> Result<Vec<PartnerBalance>, RepositoryError>;

    /// Moves the partner's own grain from the action's source harvest to the
    /// debt. `Charged` means written; `InsufficientStock` is the source balance.
    async fn offset(
        &self,
        action: &GrainDebtAction,
        movement: &Movement,
        expected_open_quantity: i64,
        records: RecordMovements<'_>,
    ) -> Result<ChargeOutcome, RepositoryError>;

    /// Replaces the typed reasons of this partner's waivers with `FORGOTTEN_REASON`, and nothing
    /// else. `None` when the event was already handled; nothing is recorded when nothing changed.
    async fn forget_waiver_reasons(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        inbox: &InboxEntry,
        record: RecordForgotten<'_>,
    ) -> Result<Option<u64>, RepositoryError>;

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError>;

    async fn find_action(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<GrainDebtAction>, RepositoryError>;
}
