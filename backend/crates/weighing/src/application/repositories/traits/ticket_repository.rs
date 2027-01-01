use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, InboxEntry, MissingProducer, MissingProduct,
};
use shared_kernel::idempotency::{Attempt, Stored};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{DomainError, Page, PageRequest, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::note_supplies::TicketNote;
use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::entities::participant_alias::ParticipantAlias;
use crate::enterprise::entities::product_alias::ProductAlias;
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::entities::scale_redo::ScaleRedo;
use crate::enterprise::entities::scale_removal::ScaleRemoval;
use crate::enterprise::entities::ticket::{PresenceStep, Ticket};
use crate::enterprise::value_objects::awaiting_alert::AlertReason;
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::do_not_post::CoveringExitKind;
use crate::enterprise::value_objects::manual_discount::ManualDiscountKind;
use crate::enterprise::value_objects::manual_ticket::{SourceDocument, manual_number};
use crate::enterprise::value_objects::normalized_name::NormalizedName;
use crate::enterprise::value_objects::period::Period;
use crate::enterprise::value_objects::plate::Plate;
use crate::enterprise::value_objects::scale_review::{RedoStatus, ScaleReview};
use crate::enterprise::value_objects::stock_status::StockStatus;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TicketAliases {
    pub product: Option<ProductAlias>,
    pub participants: Vec<ParticipantAlias>,
    pub discounts: Vec<DiscountAlias>,
}

impl TicketAliases {
    pub fn product(&self, external_id: &str) -> Option<&ProductAlias> {
        self.product
            .as_ref()
            .filter(|alias| alias.external_id() == external_id)
    }

    pub fn participant(
        &self,
        partner_type: PartnerType,
        external_id: &str,
    ) -> Option<&ParticipantAlias> {
        self.participants.iter().find(|alias| {
            alias.partner_type() == partner_type && alias.external_id() == external_id
        })
    }

    pub fn discount(&self, external_id: &str) -> Option<&DiscountAlias> {
        self.discounts
            .iter()
            .find(|alias| alias.external_id() == external_id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaleEvent {
    pub scale_id: Uuid,
    pub event_id: String,
    pub ticket_id: Uuid,
    pub fingerprint: String,
}

pub struct AlertRequest {
    pub ticket_id: Uuid,
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub catch_up_id: Option<String>,
    pub now: DateTime<Utc>,
    pub event: EventEnvelope,
}

pub struct Admission {
    pub ticket: Ticket,
    pub action: ActionPerformed,
    pub events: Vec<EventEnvelope>,
    pub scale_event: Option<ScaleEvent>,
    pub alert: Option<AlertRequest>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueAlert {
    pub ticket_id: Uuid,
    pub scale_code: String,
    pub second_weighing_at: DateTime<Utc>,
    pub producer_name: Option<String>,
    pub reason: AlertReason,
    pub catch_up_id: Option<String>,
    pub due_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub awaiting: bool,
    pub missing_product: Option<MissingProduct>,
    pub missing_producer: Option<MissingProducer>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueScale {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub alerts: Vec<DueAlert>,
    pub last_catch_up_summary_at: Option<DateTime<Utc>>,
}

#[derive(Default)]
pub struct AlertSettlement {
    pub dropped: Vec<Uuid>,
    pub postponed: Vec<Uuid>,
    pub postponed_to: Option<DateTime<Utc>>,
    pub sent: Vec<Uuid>,
    pub at: Option<DateTime<Utc>>,
    pub actions: Vec<ActionPerformed>,
    pub events: Vec<EventEnvelope>,
}

#[async_trait]
pub trait AlertBatch: Send {
    fn scale(&self) -> &DueScale;

    async fn settle(self: Box<Self>, settlement: AlertSettlement) -> Result<(), RepositoryError>;
}

pub struct Recorded {
    pub action: ActionPerformed,
    pub events: Vec<EventEnvelope>,
}

impl Recorded {
    pub fn action(action: ActionPerformed) -> Self {
        Self {
            action,
            events: Vec::new(),
        }
    }
}

pub struct PresenceVerdict {
    pub step: PresenceStep,
    pub action: Option<ActionPerformed>,
    pub events: Vec<EventEnvelope>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReversalCap {
    pub scale_id: Uuid,
    pub limit: i64,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DueRemoval {
    pub key: TicketKey,
    pub detected_at: DateTime<Utc>,
    pub episode_id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapNotice {
    pub scale_id: Uuid,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoReversalDigest {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub tickets: Vec<(Uuid, String)>,
}

pub type Decide<'a> = dyn Fn(&Ticket) -> Result<PresenceVerdict, UseCaseError> + Send + Sync + 'a;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScaleReviewSummary {
    pub removals: i64,
    pub changes: i64,
    pub reasons_pending: i64,
    pub months_closed: i64,
    pub awaiting_links: i64,
    pub rejected: i64,
    pub possible_duplicates: i64,
    pub awaiting_approval: i64,
    pub single_discounts: i64,
    pub ticket_ids: ScaleReviewTicketIds,
}

/// How many tickets each list of `ScaleReviewTicketIds` names at most.
pub const REVIEW_TICKET_IDS: usize = 200;

/// The tickets behind each count, the last to enter first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScaleReviewTicketIds {
    pub removals: Vec<Uuid>,
    pub changes: Vec<Uuid>,
    pub reasons_pending: Vec<Uuid>,
    pub months_closed: Vec<Uuid>,
    pub awaiting_links: Vec<Uuid>,
    pub rejected: Vec<Uuid>,
    pub possible_duplicates: Vec<Uuid>,
    pub awaiting_approval: Vec<Uuid>,
    pub single_discounts: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedoView {
    pub ticket_id: Uuid,
    pub redo: ScaleRedo,
    pub other_scale_code: String,
    pub difference_grams: i64,
    pub other_removed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedoWrite {
    pub redo: ScaleRedo,
    pub read_as: Option<RedoStatus>,
}

pub type Admit<'a> = dyn Fn(&TicketAliases) -> Result<Admission, DomainError> + Send + Sync + 'a;

/// What a person chose from the registries for a manual ticket: the
/// repository turns each choice into a manual alias already linked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualChoices {
    pub company_id: Uuid,
    pub user_id: Uuid,
    pub product_id: Option<Uuid>,
    pub partners: Vec<(PartnerType, Uuid)>,
    pub own_stock: bool,
    pub discounts: Vec<ManualDiscountKind>,
}

pub struct ManualSlot<'a> {
    pub scale: &'a Scale,
    pub number: i64,
    pub aliases: &'a TicketAliases,
}

pub type AdmitManual<'a> =
    dyn Fn(&ManualSlot<'_>) -> Result<Admission, DomainError> + Send + Sync + 'a;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginFilter {
    Scale,
    Manual,
}

impl OriginFilter {
    pub fn as_str(&self) -> &'static str {
        match self {
            OriginFilter::Scale => "scale",
            OriginFilter::Manual => "manual",
        }
    }
}

/// A ticket marked "Não lançar" that an exit typed by hand covers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoveredTicket {
    pub ticket_id: Uuid,
    pub scale_code: String,
    pub weight_grams: i64,
    pub removed_at_scale: bool,
    /// `Ticket::load_key` of the ticket.
    pub load_key: Option<String>,
}

/// An exit of the company's own stock typed by hand, in the stock (#150 AC-3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoveringExit {
    pub kind: CoveringExitKind,
    pub id: Uuid,
    pub product_id: Uuid,
    pub partner_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
    pub quantity_grams: i64,
    /// The manual ticket's number, "M-{n}"; none for a movement.
    pub code: Option<String>,
    pub covers: Vec<CoveredTicket>,
}

impl CoveringExit {
    /// What the exit still has, without counting `leaving`, a ticket that gives
    /// its place to another.
    pub fn free_grams(&self, leaving: Option<Uuid>) -> i64 {
        let used: i64 = self
            .covers
            .iter()
            .filter(|covered| Some(covered.ticket_id) != leaving)
            .map(|covered| covered.weight_grams)
            .sum();
        (self.quantity_grams - used).max(0)
    }
}

/// The nearest exits, and whether the company has more of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NearestExits {
    pub exits: Vec<CoveringExit>,
    pub has_more: bool,
}

pub struct ExitChoice {
    pub company_id: Uuid,
    pub kind: CoveringExitKind,
    pub id: Uuid,
}

pub struct MarkWrite {
    pub ticket: Ticket,
    /// The ticket deleted at the scale whose exit goes to `ticket` (AC-19).
    pub moved_from: Option<Ticket>,
    pub records: Vec<Recorded>,
}

/// Decides the mark from the exit read under its lock, `None` when it isn't one
/// that can cover a ticket.
pub type DecideMark<'a> =
    dyn Fn(Option<&CoveringExit>) -> Result<MarkWrite, UseCaseError> + Send + Sync + 'a;

/// Two scale tickets that may be the same load (#150), one of them marked "Não
/// lançar": `ticket_id` is the one asked about, `other_*` the one it matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PossibleDuplicate {
    pub ticket_id: Uuid,
    pub other_id: Uuid,
    pub other_code: String,
    pub other_do_not_post: bool,
    pub other_removed_at_scale: bool,
}

/// A ticket kept out of the stock by the one it may redo: `old_*`, deleted at the scale, still in
/// the stock and waiting for a person's review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldTicket {
    pub ticket_id: Uuid,
    pub old_id: Uuid,
    pub old_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateMatch {
    pub id: Uuid,
    pub code: String,
    pub manual: bool,
    pub second_weighing_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Duplicates {
    pub count: i64,
    pub matches: Vec<DuplicateMatch>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartnerFilter {
    pub partner_id: Uuid,
    pub partner_type: Option<PartnerType>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketSearch {
    pub text: String,
    pub name: Option<NormalizedName>,
    pub plate: Option<String>,
    pub document_key: Option<String>,
    pub manual_number: Option<i64>,
    pub product_ids: Vec<Uuid>,
    pub partner_ids: Vec<Uuid>,
}

impl TicketSearch {
    pub fn new(text: &str) -> Self {
        let name = NormalizedName::new(text);
        let plate = Plate::normalize(text);
        let document_key = SourceDocument::key_of(text);
        Self {
            text: text.to_string(),
            name: (!name.is_empty()).then_some(name),
            plate: (!plate.is_empty()).then_some(plate),
            document_key: (!document_key.is_empty()).then_some(document_key),
            manual_number: manual_number(text),
            product_ids: Vec::new(),
            partner_ids: Vec::new(),
        }
    }
}

/// Where a ticket is in the approval of the tickets typed by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalFilter {
    Waiting,
    Refused,
    /// Neither of the two: every other ticket.
    Clear,
}

impl ApprovalFilter {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Refused => "refused",
            Self::Clear => "none",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TicketFilter {
    pub scale_id: Option<Uuid>,
    pub period: Period,
    pub scale_code: Option<String>,
    pub direction: Option<Direction>,
    pub third_party: Option<bool>,
    pub corrected: Option<bool>,
    pub stock_status: Option<StockStatus>,
    pub product_alias_id: Option<Uuid>,
    pub participant_alias_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub partner: Option<PartnerFilter>,
    pub search: Option<TicketSearch>,
    /// `Some(true)`: only tickets whose posting left the producer's balance
    /// below zero (ADR 0013); `Some(false)`: only the others.
    pub negative_balance: Option<bool>,
    pub removed_at_scale: Option<bool>,
    /// `Some(false)` leaves out the tickets whose deletion at the scale was accepted.
    pub scale_excluded: Option<bool>,
    pub scale_review: Option<ScaleReview>,
    pub scale_kept: Option<bool>,
    pub scale_redo_target: Option<bool>,
    pub origin: Option<OriginFilter>,
    pub possible_duplicate: Option<bool>,
    pub manual_approval: Option<ApprovalFilter>,
    /// `Some(true)`: only the tickets refused because their month is closed; `Some(false)`: only
    /// the others.
    pub awaiting_month: Option<bool>,
    pub do_not_post: Option<bool>,
    /// `Some(true)`: only the tickets with a single kind of discount, or none on
    /// `discounted_product_ids`, nobody approved yet.
    pub single_discount_waiting: Option<bool>,
    /// The products that usually have discounts; read only with `single_discount_waiting`.
    pub discounted_product_ids: Vec<Uuid>,
    /// `Some(true)`: only the scale tickets of 60 t or more nobody checked yet.
    pub weight_check_waiting: Option<bool>,
    /// `false` hides the removed tickets; `true` shows only them.
    pub removed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TicketKey {
    pub company_id: Uuid,
    pub id: Uuid,
    pub second_weighing_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AwaitingScale {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub ticket_ids: Vec<Uuid>,
}

pub struct RemovalAnswer<'a> {
    pub removal: &'a ScaleRemoval,
    pub was_returned: bool,
    pub action: &'a ActionPerformed,
    pub events: &'a [EventEnvelope],
}

pub struct StockAnswer<'a> {
    pub ticket: &'a Ticket,
    pub action: &'a ActionPerformed,
    pub extra: &'a [Recorded],
    pub scale_removal: Option<RemovalAnswer<'a>>,
}

#[async_trait]
pub trait TicketRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Ticket>, RepositoryError>;

    async fn find_any(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<Ticket>, RepositoryError>;

    async fn find_by_external_id(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        external_id: &str,
    ) -> Result<Option<Ticket>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TicketFilter,
        page: &PageRequest,
    ) -> Result<Page<Ticket>, RepositoryError>;

    async fn register(
        &self,
        candidates: &TicketAliases,
        admit: &Admit<'_>,
    ) -> Result<Ticket, RepositoryError>;

    async fn resend(
        &self,
        candidates: &TicketAliases,
        apply: &Admit<'_>,
    ) -> Result<Ticket, RepositoryError>;

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError>;

    /// Creates a manual ticket in one transaction, in this lock order: the
    /// claim of the attempt with the ticket's id, the company's manual scale (created when missing), the next number, the
    /// manual aliases, then the ticket with its `manual_tickets` row.
    async fn register_manual(
        &self,
        choices: &ManualChoices,
        claim: Option<(&Attempt, Uuid)>,
        admit: &AdmitManual<'_>,
    ) -> Result<Ticket, RepositoryError>;

    /// The manual aliases of the choices, created already linked when
    /// missing (the correction of a manual ticket).
    async fn manual_aliases(
        &self,
        choices: &ManualChoices,
    ) -> Result<TicketAliases, RepositoryError>;

    /// Tickets of the company not removed, scale or manual, in `direction`,
    /// with that tractor plate and a second weighing on `day` (Brasília):
    /// the count and the first 5 by `second_weighing_at, id`.
    async fn duplicates(
        &self,
        company_id: Uuid,
        direction: Direction,
        plate: &Plate,
        day: NaiveDate,
    ) -> Result<Duplicates, RepositoryError>;

    /// The tickets not removed with the same load key (`Ticket::load_key`) as each
    /// of `ticket_ids`. Between scale tickets: for one not marked "Não lançar", the
    /// marked ones; for a marked one, those posted or on their way. Between a scale
    /// ticket and a manual one: for one out of the stock, those of the other origin
    /// posted or on their way, until as many scale tickets that waited beside them
    /// were removed as there are manual ones. A person's posting anyway for that key ends the
    /// comparison. Read each time, never stored.
    async fn possible_duplicates(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<Vec<PossibleDuplicate>, RepositoryError>;

    /// The id and the code of a ticket not removed that is marked "Não lançar" against the
    /// manual ticket `id`, if any.
    async fn covered_ticket(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<(Uuid, String)>, RepositoryError>;

    /// The note tied to the ticket whose purchase of supplies puts the goods in the stock, if
    /// any (`NoteSupplies`). Every write that sends an entry to the stock asks it again.
    async fn note_with_supplies(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TicketNote>, RepositoryError>;

    /// The exits typed by hand of `product_id`, manual `Exit`s and `Posted`
    /// manual tickets of the company's own stock, the 50 of each nearest to
    /// `near`, nearest first, each with the tickets it covers.
    async fn covering_exits(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        near: DateTime<Utc>,
    ) -> Result<NearestExits, RepositoryError>;

    /// The exits that cover marked tickets (`DoNotPost::covered_by_id`), in one
    /// read for all of them; one no longer in the stock is left out.
    async fn exits_by_ids(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<CoveringExit>, RepositoryError>;

    /// Marks a ticket "Não lançar" in one transaction. The exit is locked first,
    /// before any other lock, and read after that, so two tickets never take the
    /// last of it and it isn't reversed meanwhile; then `decide` runs and what
    /// it answers is saved. `Conflict` when a ticket changed since it was read,
    /// or `moved_from` came back to the scale.
    async fn mark_do_not_post(
        &self,
        choice: &ExitChoice,
        decide: &DecideMark<'_>,
    ) -> Result<Ticket, UseCaseError>;

    async fn find_event(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        event_id: &str,
    ) -> Result<Option<ScaleEvent>, RepositoryError>;

    async fn record_event(
        &self,
        event: &ScaleEvent,
        ticket: Option<&Ticket>,
    ) -> Result<(), RepositoryError>;

    /// Every write that sends a scale ticket to the stock compares it, in its
    /// transaction, with the tickets marked "Não lançar" (`possible_duplicates`).
    /// On a match the ticket is saved `Rejected` with `possible_duplicate`, its
    /// request to the stock isn't published, and that ticket is answered here;
    /// `None` when it was saved as given.
    async fn save(
        &self,
        ticket: &Ticket,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<Option<Ticket>, RepositoryError>;

    async fn report_presence(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        external_id: &str,
        decide: &Decide<'_>,
    ) -> Result<Option<PresenceVerdict>, UseCaseError>;

    /// Answers the ticket as it was saved when the comparison of loads kept it
    /// out of the stock; the two saves below do too.
    async fn save_scale_removal(
        &self,
        ticket: &Ticket,
        removal: &ScaleRemoval,
        records: &[Recorded],
    ) -> Result<Option<Ticket>, RepositoryError>;

    async fn save_scale_resolution(
        &self,
        ticket: &Ticket,
        removal: &ScaleRemoval,
        records: &[Recorded],
        cap_notice: Option<CapNotice>,
        reversal_cap: Option<ReversalCap>,
    ) -> Result<Option<Ticket>, RepositoryError>;

    /// Answers as `save`.
    async fn save_scale_change_resolution(
        &self,
        ticket: &Ticket,
        records: &[Recorded],
        cap_notice: Option<CapNotice>,
        reversal_cap: Option<ReversalCap>,
    ) -> Result<Option<Ticket>, RepositoryError>;

    /// Tickets of every company, not removed, whose change episode is
    /// `open` with the stock not in flight, or `in_review` with its links not
    /// read yet; by `(detected_at, episode id)` after `after`, at most `limit`.
    async fn scale_changes_due(
        &self,
        after: Option<DueRemoval>,
        limit: i64,
    ) -> Result<Vec<DueRemoval>, RepositoryError>;

    /// Every pair (rejected ones included) where the ticket is the old or
    /// the new one, with the other ticket's code and the difference of the
    /// final weights (new minus old), oldest first.
    async fn find_redos(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Vec<RedoView>, RepositoryError>;

    /// The pairs not rejected of every ticket of a page, in one read; each
    /// view names the ticket it was read for (`ticket_id`).
    async fn find_open_redos(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<Vec<RedoView>, RepositoryError>;

    async fn find_redo(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ScaleRedo>, RepositoryError>;

    /// Writes the pairs (new ones inserted, known ones updated while still
    /// in the status they were read in) with their records, and the ticket's
    /// deletion episode when given, in one transaction.
    async fn save_redos(
        &self,
        company_id: Uuid,
        ticket: Option<(&Ticket, &ScaleRemoval)>,
        redos: &[RedoWrite],
        records: &[Recorded],
    ) -> Result<Option<Ticket>, RepositoryError>;

    /// Tickets of every company, not removed, whose deletion episode waits
    /// for the resolver: `open` with the stock not in flight, `in_review`
    /// without its links read, or reversed by the system and not yet checked
    /// for links after the reversal; by
    /// `(detected_at, episode id)` after `after`, at most `limit`.
    async fn scale_removals_due(
        &self,
        after: Option<DueRemoval>,
        limit: i64,
    ) -> Result<Vec<DueRemoval>, RepositoryError>;

    /// Per scale, the tickets the system reversed automatically with
    /// `reversed_at` in `[from, to)`, skipping the scales already summarized
    /// for `day`.
    async fn auto_reversals_between(
        &self,
        day: NaiveDate,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<AutoReversalDigest>, RepositoryError>;

    /// Records the summary of `day` for the scale with its audit and event;
    /// `false` when it was already recorded (nothing written).
    async fn record_auto_reversal_summary(
        &self,
        scale_id: Uuid,
        day: NaiveDate,
        action: &ActionPerformed,
        event: &EventEnvelope,
    ) -> Result<bool, RepositoryError>;

    /// `discounted_product_ids`: the products that usually have discounts.
    async fn scale_review_summary(
        &self,
        company_id: Uuid,
        discounted_product_ids: &[Uuid],
    ) -> Result<ScaleReviewSummary, RepositoryError>;

    async fn answer(
        &self,
        inbox: &InboxEntry,
        change: Option<StockAnswer<'_>>,
    ) -> Result<bool, RepositoryError>;

    async fn answer_reposts(
        &self,
        inbox: &InboxEntry,
        reposts: &[Admission],
    ) -> Result<bool, RepositoryError>;

    async fn awaiting_complete(
        &self,
        after: Option<TicketKey>,
        limit: i64,
    ) -> Result<Vec<TicketKey>, RepositoryError>;

    /// The tickets of every company still flagged `repost_due` by the
    /// rollout of ADR 0013 (removed or not), oldest `second_weighing_at`
    /// first, at most `limit`.
    async fn repost_due(&self, limit: i64) -> Result<Vec<TicketKey>, RepositoryError>;

    /// Clears the rollout flag of a ticket the rollout no longer reposts.
    async fn clear_repost_due(&self, company_id: Uuid, id: Uuid) -> Result<(), RepositoryError>;

    /// The (company, month) of the tickets refused with `period_closed`, the month as its first
    /// day in Brasília; tickets removed or held by a deletion at the scale are left out, and so are
    /// those that redo one deleted there, still in the stock and waiting for a person's review.
    async fn months_awaited(&self) -> Result<Vec<(Uuid, NaiveDate)>, RepositoryError>;

    /// The tickets of `months_awaited` in these months that come after `after`, oldest
    /// `second_weighing_at` first, at most `limit`.
    async fn awaiting_months(
        &self,
        months: &[(Uuid, NaiveDate)],
        after: Option<&TicketKey>,
        limit: i64,
    ) -> Result<Vec<TicketKey>, RepositoryError>;

    /// Which of these tickets, refused with `period_closed` or marked "Não lançar" (the mark
    /// forgets the refusal), are held by an old one in review.
    async fn old_ones_in_review(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<HeldTicket>, RepositoryError>;

    async fn awaiting_alerts(
        &self,
        arrived_before: DateTime<Utc>,
    ) -> Result<Vec<AwaitingScale>, RepositoryError>;

    /// The scale with the oldest due alert, among those not in `tried_scales`. The scale enters
    /// the list before its alerts are read, so one that fails is not picked again in the same run.
    async fn begin_alert_dispatch(
        &self,
        now: DateTime<Utc>,
        tried_scales: &mut Vec<Uuid>,
    ) -> Result<Option<Box<dyn AlertBatch>>, RepositoryError>;

    async fn mark_alerted(
        &self,
        ticket_ids: &[Uuid],
        at: DateTime<Utc>,
        action: &ActionPerformed,
        event: &EventEnvelope,
    ) -> Result<(), RepositoryError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_matches_names_without_accents_and_plates_without_symbols() {
        let search = TicketSearch::new("Abc-1D23");

        assert_eq!(search.text, "Abc-1D23");
        assert_eq!(search.name.unwrap().as_str(), "abc1d23");
        assert_eq!(search.plate.as_deref(), Some("ABC1D23"));
    }

    #[test]
    fn a_search_of_symbols_only_has_no_name_or_plate() {
        let search = TicketSearch::new("%_");

        assert!(search.name.is_none());
        assert!(search.plate.is_none());
    }
}
