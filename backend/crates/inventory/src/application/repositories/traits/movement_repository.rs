use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::scope::{HarvestScope, OwnerScope};
use crate::enterprise::entities::movement::Movement;
use crate::enterprise::value_objects::movement::origin::{MovementOrigin, OriginKind};
use crate::enterprise::value_objects::period::Period;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MovementFilter {
    pub product_id: Option<Uuid>,
    pub owner: OwnerScope,
    pub harvest: HarvestScope,
    pub kind: Option<MovementKind>,
    pub used_in_harvest_id: Option<Uuid>,
    pub origin: Option<OriginKind>,
    pub origin_id: Option<Uuid>,
    pub period: Period,
}

pub struct MovementRecords {
    pub actions: Vec<ActionPerformed>,
    pub events: Vec<EventEnvelope>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegativeBalance {
    pub movement_id: Uuid,
    pub company_id: Uuid,
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
}

impl NegativeBalance {
    pub fn of(negatives: &[NegativeBalance], movement_id: Uuid) -> Vec<NegativeBalance> {
        negatives
            .iter()
            .filter(|negative| negative.movement_id == movement_id)
            .copied()
            .collect()
    }
}

pub type RecordMovements<'a> =
    &'a (dyn Fn(&[Movement], &[NegativeBalance]) -> MovementRecords + Send + Sync);

/// ADR 0031 D3: the balance a line could not take from, as the transaction
/// locked it (`current`) and as the line would leave it (`resulting`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortfall {
    pub index: usize,
    pub line: usize,
    pub company_id: Uuid,
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub current: i64,
    pub resulting: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Registration {
    Registered(Vec<Movement>, Vec<NegativeBalance>),
    InsufficientStock(Shortfall),
    NegativeUnconfirmed(Shortfall),
    Overflow(usize, usize),
    Unavailable(&'static str),
    AlreadyProcessed,
}

/// ADR 0031 D5 (Alicerce L-3): the write applies each movement's own flag;
/// the preview assumes every `OnConfirmation` line confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirmation {
    AsSent,
    Assume,
}

/// A line the batch would leave below zero, with the balance before it (after
/// the earlier lines of the batch) and after it, and whether the movement
/// needs the confirmation it did not carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineBalance {
    pub index: usize,
    pub line: usize,
    pub company_id: Uuid,
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub current: i64,
    pub resulting: i64,
    pub confirmation_required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked {
    Passed(Vec<LineBalance>),
    Refused(Registration),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsedItem {
    pub product_id: Uuid,
    pub quantity: i64,
    pub cost: i64,
}

#[async_trait]
pub trait MovementRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Movement>, RepositoryError>;

    async fn find_by_origin(
        &self,
        company_id: Uuid,
        origin: MovementOrigin,
    ) -> Result<Vec<Movement>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &MovementFilter,
        page: &PageRequest,
    ) -> Result<Page<Movement>, RepositoryError>;

    async fn used_in(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<Vec<UsedItem>, RepositoryError>;

    async fn register(
        &self,
        movements: &[Movement],
        inbox: Option<&InboxEntry>,
        records: RecordMovements<'_>,
    ) -> Result<Registration, RepositoryError>;

    /// ADR 0031 D4: the batch route's registration, in one transaction that
    /// waits at most `lock_timeout` for each lock; a contended lock is
    /// `RepositoryError::Conflict(shared_kernel::CONTENTION)`.
    async fn register_batch(
        &self,
        movements: &[Movement],
        records: RecordMovements<'_>,
        lock_timeout: std::time::Duration,
    ) -> Result<Registration, RepositoryError>;

    /// ADR 0031 D5: every step of `register_batch`, with each `OnConfirmation`
    /// line assumed confirmed, then a rollback; it has no commit step.
    async fn check_register(
        &self,
        movements: &[Movement],
        records: RecordMovements<'_>,
        lock_timeout: std::time::Duration,
    ) -> Result<Checked, RepositoryError>;

    async fn answer(
        &self,
        inbox: &InboxEntry,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError>;
}
