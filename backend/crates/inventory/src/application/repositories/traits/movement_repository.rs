use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::idempotency::{Attempt, Stored};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::scope::{HarvestScope, OwnerScope};
use crate::application::ports::undo_check::UndoAccounts;
use crate::enterprise::entities::movement::{BalanceKey, Movement};
use crate::enterprise::value_objects::movement::entry_reversal_acceptance::EntryReversalAcceptance;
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

/// The movement, by its place in the registration, dated in a month its company closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosedMonth {
    pub index: usize,
    pub company_id: Uuid,
    pub month: NaiveDate,
}

/// The `RepositoryError::Conflict` of a movement that `keeps_partner_debt` and would add to a
/// partner's balance below zero, followed by the movement's index in the write. Nothing is written.
pub const PARTNER_DEBT: &str = "partner_debt:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Registration {
    Registered(Vec<Movement>, Vec<NegativeBalance>),
    InsufficientStock(Shortfall),
    NegativeUnconfirmed(Shortfall),
    Overflow(usize, usize),
    Unavailable(&'static str),
    PeriodClosed(ClosedMonth),
    AlreadyProcessed,
}

/// #150 AC-10: the reversal of a manual exit, or the ticket the exit covers,
/// with nothing written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExitReversal {
    Answered(Registration),
    CoversTicket { id: Uuid, code: String },
}

/// ADR 0031 D4: each lock wait of the batch routes and the work before their
/// commit. The commit itself is never bounded, so a write whose commit was sent
/// is never answered as "nothing written" (Ferrolho S2 L-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchLimits {
    pub lock_timeout: std::time::Duration,
    pub deadline: std::time::Duration,
}

impl Default for BatchLimits {
    fn default() -> Self {
        Self {
            lock_timeout: std::time::Duration::from_secs(3),
            deadline: std::time::Duration::from_secs(10),
        }
    }
}

/// What `finance` recorded in the transaction that held its month's key and checked the month,
/// named by the usecase of that event. Every other movement has its month checked here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcceptedByFinance {
    Purchase,
    InputPurchase,
    HarvestClosing,
}

impl AcceptedByFinance {
    pub fn covers(self, movement: &Movement) -> bool {
        movement.origin().kind()
            == match self {
                AcceptedByFinance::Purchase => OriginKind::Purchase,
                AcceptedByFinance::InputPurchase => OriginKind::InputPurchase,
                AcceptedByFinance::HarvestClosing => OriginKind::HarvestClosing,
            }
    }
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

/// EST-12: what took grain out of a balance since a ticket's entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    pub page: Page<Movement>,
    /// The grams bought, of every page together.
    pub purchased: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsedItem {
    pub product_id: Uuid,
    pub quantity: i64,
    pub cost: i64,
}

/// Every write refuses, with nothing written, a movement of a month its company closed
/// (`Registration::PeriodClosed`), read under the month's shared period key (ADR 0045 D7.7).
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

    /// The corrections in force that moved the grain of this ticket's entry to another harvest or
    /// to none, the last first.
    async fn find_moves_of(
        &self,
        company_id: Uuid,
        entry_id: Uuid,
    ) -> Result<Vec<Movement>, RepositoryError>;

    /// The movements in force, the last first, that took from `balance` since this ticket's entry:
    /// registered after it, or dated on its day in Brasília or later. The corrections that moved
    /// the entry itself are not among them.
    async fn taken_since(
        &self,
        entry: &Movement,
        balance: BalanceKey,
        page: &PageRequest,
    ) -> Result<Taken, RepositoryError>;

    /// A person's later acceptance of the same entry replaces the earlier one.
    async fn accept_entry_reversal(
        &self,
        acceptance: &EntryReversalAcceptance,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn find_entry_reversal_acceptance(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
        accepted_by: Uuid,
    ) -> Result<Option<EntryReversalAcceptance>, RepositoryError>;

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

    /// `register` of reversals that undo what the finance has in `accounts`, held at the end of the
    /// same transaction: `Conflict`, with nothing written, when one changed since it was checked.
    async fn register_reversal(
        &self,
        reversals: &[Movement],
        inbox: Option<&InboxEntry>,
        records: RecordMovements<'_>,
        accounts: &UndoAccounts,
    ) -> Result<Registration, RepositoryError>;

    /// `register_reversal` of the manual exit `exit_id`, refused while the
    /// exit covers a ticket marked "Não lançar". Under the lock of the exit, so a
    /// mark saved at the same moment is seen.
    async fn register_exit_reversal(
        &self,
        company_id: Uuid,
        exit_id: Uuid,
        reversals: &[Movement],
        records: RecordMovements<'_>,
        accounts: &UndoAccounts,
    ) -> Result<ExitReversal, RepositoryError>;

    /// `register` of what the financeiro accepted with the month open: the month of these
    /// movements is not checked again.
    async fn register_accepted(
        &self,
        accepted: AcceptedByFinance,
        movements: &[Movement],
        inbox: &InboxEntry,
        records: RecordMovements<'_>,
    ) -> Result<Registration, RepositoryError>;

    /// `register` of one movement, claiming the attempt first.
    async fn register_attempt(
        &self,
        movement: &Movement,
        attempt: &Attempt,
        records: RecordMovements<'_>,
    ) -> Result<Registration, RepositoryError>;

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError>;

    /// ADR 0031 D4: the batch route's registration, in one transaction that
    /// waits at most `lock_timeout` for each lock and `deadline` for the work
    /// before its commit; a contended lock or the deadline is
    /// `RepositoryError::Conflict(shared_kernel::CONTENTION)`, with nothing
    /// written. The commit is awaited without a bound: its failure is an
    /// unexpected error (outcome unknown), never a contention.
    async fn register_batch(
        &self,
        movements: &[Movement],
        records: RecordMovements<'_>,
        limits: BatchLimits,
    ) -> Result<Registration, RepositoryError>;

    /// ADR 0031 D5: every step of `register_batch`, with each `OnConfirmation`
    /// line assumed confirmed, then a rollback; it has no commit step.
    async fn check_register(
        &self,
        movements: &[Movement],
        records: RecordMovements<'_>,
        limits: BatchLimits,
    ) -> Result<Checked, RepositoryError>;

    async fn answer(
        &self,
        inbox: &InboxEntry,
        events: &[EventEnvelope],
    ) -> Result<bool, RepositoryError>;
}
