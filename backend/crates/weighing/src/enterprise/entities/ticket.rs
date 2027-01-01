use std::collections::HashSet;

use chrono::{DateTime, Duration, Utc};
use chrono_tz::America::Sao_Paulo;
use rust_decimal::Decimal;
use shared_kernel::DomainError;
use shared_kernel::value_objects::{PartnerType, TicketStockKind};
use uuid::Uuid;

use crate::enterprise::entities::scale_change::{
    DetectedChange, ScaleChange, change_not_in_review,
};
use crate::enterprise::entities::scale_removal::{
    OutOfStock, ReviewReversal, ScaleRemoval, not_in_review, not_open,
};
use crate::enterprise::entities::ticket_change::{
    CorrectionSource, FieldChange, FieldValue, SCALE_TRANSPORT_REASON, source_of_resend,
};
use crate::enterprise::value_objects::deletion_reason::DeletionReason;
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::discount_values::{
    DiscountPercentage, DiscountWeight, MeasuredValue,
};
use crate::enterprise::value_objects::do_not_post::DoNotPost;
use crate::enterprise::value_objects::manual_ticket::MANUAL_GROSS_CONFIRM_FROM_KG;
use crate::enterprise::value_objects::manual_ticket::{
    ManualApproval, ManualDecision, ManualTicketData, SourceDocument, TicketOrigin,
};
use crate::enterprise::value_objects::negative_balance::NegativeBalance;
use crate::enterprise::value_objects::participant_link::ParticipantLink;
use crate::enterprise::value_objects::plate::Plate;
use crate::enterprise::value_objects::presence::SettledReport;
use crate::enterprise::value_objects::reason::Reason;
use crate::enterprise::value_objects::residue::{ResidueAnswer, TicketResidue};
use crate::enterprise::value_objects::scale_review::{
    EventActor, NOTICE_WINDOW, ReviewGates, ReviewReason, ScaleChangeStatus, ScaleRemovalStatus,
};
use crate::enterprise::value_objects::single_discount::SingleDiscountApproval;
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::enterprise::value_objects::text::{
    DISCOUNT_NAME, EXTERNAL_ID, PARTICIPANT_NAME, PRODUCT_NAME, SCALE_CODE,
};
use crate::enterprise::value_objects::ticket_link::TicketLink;
use crate::enterprise::value_objects::weight_check::WeightCheck;
use crate::enterprise::value_objects::weights::{
    check_discount_total, check_weighings, check_weights, kilograms, moment, repeated_discount,
    repeated_participant,
};

pub const PARTNER_TYPES: [PartnerType; 5] = [
    PartnerType::Producer,
    PartnerType::Customer,
    PartnerType::Carrier,
    PartnerType::Driver,
    PartnerType::GrainMerchant,
];

const IN_STOCK_CORRECTION: &str =
    "Desfaça o lançamento do ticket no estoque antes de corrigir este campo.";
const IN_STOCK_REMOVAL: &str = "Desfaça o lançamento do ticket no estoque antes de removê-lo.";
const IN_STOCK_MARK: &str =
    "Desfaça o lançamento do ticket no estoque antes de marcar “Não lançar”.";
const IN_STOCK_RESEND: &str = "Desfaça o lançamento do ticket no estoque antes de reenviá-lo.";
const IN_STOCK_HARVEST: &str =
    "Desfaça o lançamento do ticket no estoque antes de mudar a safra dele.";
/// The refusal of a ticket that waits for a person because one marked "Não
/// lançar" has the same tractor plate, direction and day (#150).
pub const POSSIBLE_DUPLICATE: &str = "possible_duplicate";
/// The goods of the load enter the stock by the purchase of supplies of the ticket's note (#184).
pub const NOTE_HAS_PURCHASE: &str = "ticket_note_has_purchase";
/// The refusals of a manual ticket out of the stock until a responsible person approves it.
pub const AWAITING_APPROVAL: &str = "awaiting_approval";
pub const APPROVAL_REFUSED: &str = "approval_refused";
pub const SCALE_RESEND_REASON: &str = "Corrigido pela balança";
pub const MAX_REMOVALS_PER_DAY: usize = 5;
pub const MAX_CHANGES_PER_DAY: usize = 5;
const CHANGE_WINDOW: Duration = Duration::hours(24);
const CHECKED_TOGETHER: [&str; 5] = [
    "tare_weight_kg",
    "gross_weight_kg",
    "first_weighing_at",
    "second_weighing_at",
    "discounts",
];
const REMOVAL_WINDOW: Duration = Duration::hours(24);
const REMOVED_AT_SCALE: &str =
    "Este ticket foi excluído na balança. Decida a exclusão antes de alterá-lo.";

fn rule(code: &'static str, message: &str) -> DomainError {
    DomainError::Rule {
        code,
        message: message.to_string(),
    }
}

fn not_awaiting_approval() -> DomainError {
    rule(
        "manual_ticket_not_waiting",
        "Este ticket não está esperando aprovação.",
    )
}

fn rank(partner_type: PartnerType) -> usize {
    PARTNER_TYPES
        .iter()
        .position(|candidate| *candidate == partner_type)
        .unwrap_or(PARTNER_TYPES.len())
}

pub fn moves_stock(partner_type: PartnerType) -> bool {
    matches!(partner_type, PartnerType::Producer | PartnerType::Customer)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresenceStep {
    Ignored,
    Limited,
    Moved {
        mark: DateTime<Utc>,
        kept_noop: bool,
    },
    Opened {
        mark: DateTime<Utc>,
        removal: Box<ScaleRemoval>,
    },
    Returned {
        mark: DateTime<Utc>,
        before: Box<ScaleRemoval>,
        after: Box<ScaleRemoval>,
    },
    DeletedAgain {
        mark: DateTime<Utc>,
        before: Box<ScaleRemoval>,
        after: Box<ScaleRemoval>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalChange {
    pub before: ScaleRemoval,
    pub after: ScaleRemoval,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalReversal {
    pub change: RemovalChange,
    pub movement_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketProduct {
    name: Option<String>,
    alias_id: Uuid,
}

impl TicketProduct {
    pub fn new(name: Option<&str>, alias_id: Uuid) -> Result<Self, DomainError> {
        Ok(Self {
            name: PRODUCT_NAME.optional(name)?,
            alias_id,
        })
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn alias_id(&self) -> Uuid {
        self.alias_id
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Participant {
    partner_type: PartnerType,
    name: Option<String>,
    alias_id: Uuid,
}

impl Participant {
    pub fn new(
        partner_type: PartnerType,
        name: Option<&str>,
        alias_id: Uuid,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            partner_type,
            name: PARTICIPANT_NAME.optional(name)?,
            alias_id,
        })
    }

    pub fn partner_type(&self) -> PartnerType {
        self.partner_type
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn alias_id(&self) -> Uuid {
        self.alias_id
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discount {
    name: Option<String>,
    alias_id: Uuid,
    measured_value: Option<MeasuredValue>,
    discount_percentage: Option<DiscountPercentage>,
    weight: DiscountWeight,
}

impl Discount {
    pub fn new(
        name: Option<&str>,
        alias_id: Uuid,
        measured_value: Option<Decimal>,
        discount_percentage: Option<Decimal>,
        weight: DiscountWeight,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            name: DISCOUNT_NAME.optional(name)?,
            alias_id,
            measured_value: measured_value.map(MeasuredValue::new).transpose()?,
            discount_percentage: discount_percentage
                .map(DiscountPercentage::new)
                .transpose()?,
            weight,
        })
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn alias_id(&self) -> Uuid {
        self.alias_id
    }

    pub fn measured_value(&self) -> Option<Decimal> {
        self.measured_value.map(|value| value.value())
    }

    pub fn discount_percentage(&self) -> Option<Decimal> {
        self.discount_percentage.map(|value| value.value())
    }

    pub fn weight_grams(&self) -> i64 {
        self.weight.grams()
    }

    pub fn weight_kg(&self) -> Decimal {
        self.weight.kg()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketCorrection {
    corrected_at: DateTime<Utc>,
    user_id: Option<Uuid>,
    reason: String,
    fields: Vec<String>,
    source: CorrectionSource,
    changes: Option<Vec<FieldChange>>,
    scale_change_id: Option<Uuid>,
}

impl TicketCorrection {
    pub fn restore(
        corrected_at: DateTime<Utc>,
        user_id: Option<Uuid>,
        reason: &str,
        fields: Vec<String>,
    ) -> Result<Self, DomainError> {
        if fields.is_empty() {
            return Err(DomainError::Invalid {
                field: "fields",
                message: "Uma correção altera ao menos um campo.".to_string(),
            });
        }
        Ok(Self {
            corrected_at,
            user_id,
            reason: Reason::stored(reason)?.as_str().to_string(),
            fields,
            source: CorrectionSource::restore(None, user_id.is_some())?,
            changes: None,
            scale_change_id: None,
        })
    }

    pub fn with_history(
        mut self,
        source: Option<&str>,
        changes: Option<Vec<FieldChange>>,
        scale_change_id: Option<Uuid>,
    ) -> Result<Self, DomainError> {
        self.source = CorrectionSource::restore(source, self.user_id.is_some())?;
        self.changes = changes;
        self.scale_change_id = scale_change_id;
        Ok(self)
    }

    pub fn scale_change_id(&self) -> Option<Uuid> {
        self.scale_change_id
    }

    pub fn source(&self) -> CorrectionSource {
        self.source
    }

    pub fn changes(&self) -> Option<&[FieldChange]> {
        self.changes.as_deref()
    }

    pub fn corrected_at(&self) -> DateTime<Utc> {
        self.corrected_at
    }

    pub fn user_id(&self) -> Option<Uuid> {
        self.user_id
    }

    pub fn reason(&self) -> &str {
        &self.reason
    }

    pub fn fields(&self) -> &[String] {
        &self.fields
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketStock {
    status: StockStatus,
    movement_id: Option<Uuid>,
    rejection: Option<String>,
    rejection_title_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    weight_grams: Option<i64>,
    alerted_at: Option<DateTime<Utc>>,
    negative_balance: Option<NegativeBalance>,
    repost_due: bool,
    posted_harvest: Option<Option<Uuid>>,
    do_not_post: Option<DoNotPost>,
    posted_anyway_for: Option<String>,
    ever_posted: Option<bool>,
    without_harvest: bool,
    residue: Option<ResidueAnswer>,
}

impl TicketStock {
    fn skipped() -> Self {
        Self {
            status: StockStatus::Skipped,
            movement_id: None,
            rejection: None,
            rejection_title_id: None,
            harvest_id: None,
            weight_grams: None,
            alerted_at: None,
            negative_balance: None,
            repost_due: false,
            posted_harvest: None,
            do_not_post: None,
            posted_anyway_for: None,
            ever_posted: Some(false),
            without_harvest: false,
            residue: None,
        }
    }

    /// Restores whether the ticket was ever in the stock; `None` on a row written before it
    /// was recorded. A situation only a posted ticket has says so by itself, and is recorded
    /// when the ticket is next saved.
    pub fn with_ever_posted(mut self, ever_posted: Option<bool>) -> Self {
        let posted = matches!(
            self.status,
            StockStatus::Posted | StockStatus::ReversalRequested | StockStatus::Reverted
        );
        self.ever_posted = if posted { Some(true) } else { ever_posted };
        self
    }

    pub fn ever_posted(&self) -> Option<bool> {
        self.ever_posted
    }

    /// A row that never recorded it counts as posted once its weight was sent to the stock.
    fn was_ever_posted(&self) -> bool {
        self.status.holds_movement()
            || self.status == StockStatus::Reverted
            || self.ever_posted.unwrap_or(self.weight_grams.is_some())
    }

    pub fn with_posted_harvest(mut self, posted_harvest: Option<Option<Uuid>>) -> Self {
        self.posted_harvest = posted_harvest;
        self
    }

    /// Restores the mark "Não lançar" (#150): the load left in an exit typed by
    /// hand, so this ticket never goes to the stock.
    pub fn with_do_not_post(mut self, do_not_post: Option<DoNotPost>) -> Self {
        self.do_not_post = do_not_post;
        self
    }

    /// Restores the comparison a person overrode to post a possible duplicate.
    pub fn with_posted_anyway_for(mut self, posted_anyway_for: Option<String>) -> Self {
        self.posted_anyway_for = posted_anyway_for;
        self
    }

    pub fn with_without_harvest(mut self, without_harvest: bool) -> Self {
        self.without_harvest = without_harvest;
        self
    }

    pub fn with_residue(mut self, residue: Option<ResidueAnswer>) -> Self {
        self.residue = residue;
        self
    }

    /// The answer of the last posting: an entry of residue goes out with the ticket's movement,
    /// and the reason there was none stays until the ticket is sent again.
    pub fn residue_answer(&self) -> Option<ResidueAnswer> {
        self.residue.filter(|answer| match answer {
            ResidueAnswer::Recorded(_) => self.status.holds_movement(),
            ResidueAnswer::Skipped(_) => {
                self.status.holds_movement() || self.status == StockStatus::Reverted
            }
        })
    }

    pub fn residue(&self) -> Option<TicketResidue> {
        match self.residue_answer() {
            Some(ResidueAnswer::Recorded(residue)) => Some(residue),
            _ => None,
        }
    }

    pub fn residue_movement_id(&self) -> Option<Uuid> {
        self.residue().map(|residue| residue.movement_id())
    }

    /// A person said the ticket belongs to no harvest; a harvest chosen later wins.
    pub fn without_harvest(&self) -> bool {
        self.without_harvest && self.harvest_id.is_none()
    }

    pub fn do_not_post(&self) -> bool {
        self.do_not_post.is_some()
    }

    pub fn mark(&self) -> Option<&DoNotPost> {
        self.do_not_post.as_ref()
    }

    pub fn posted_anyway_for(&self) -> Option<&str> {
        self.posted_anyway_for.as_deref()
    }

    pub fn posted_harvest(&self) -> Option<Option<Uuid>> {
        self.posted_harvest
    }

    pub fn restore(
        status: StockStatus,
        movement_id: Option<Uuid>,
        rejection: Option<String>,
        harvest_id: Option<Uuid>,
        weight_grams: Option<i64>,
        alerted_at: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        let corrupt = |message: &str| DomainError::Invalid {
            field: "stock_status",
            message: message.to_string(),
        };
        if movement_id.is_some() != status.holds_movement() {
            return Err(corrupt("O movimento do ticket não combina com a situação."));
        }
        if rejection.is_some() && !status.may_keep_rejection()
            || rejection.is_none() && status == StockStatus::Rejected
        {
            return Err(corrupt("A recusa do ticket não combina com a situação."));
        }
        if weight_grams.is_some_and(|grams| grams <= 0) {
            return Err(corrupt(
                "O peso lançado no estoque deve ser maior que zero.",
            ));
        }
        Ok(Self {
            status,
            movement_id,
            rejection,
            rejection_title_id: None,
            harvest_id,
            weight_grams,
            alerted_at,
            negative_balance: None,
            repost_due: false,
            posted_harvest: None,
            do_not_post: None,
            posted_anyway_for: None,
            ever_posted: None,
            without_harvest: false,
            residue: None,
        })
    }

    pub fn with_rejection_title(mut self, title_id: Option<Uuid>) -> Self {
        self.rejection_title_id = title_id;
        self
    }

    /// The bill that still has money, while the stock's refusal to undo the posting stands.
    pub fn rejection_title_id(&self) -> Option<Uuid> {
        self.rejection_title_id
            .filter(|_| self.status == StockStatus::Posted && self.rejection.is_some())
    }

    /// Restores the balance the posting left below zero (ADR 0013): only a
    /// ticket `Posted` or `ReversalRequested` keeps one.
    pub fn with_negative_balance(
        mut self,
        negative_balance: Option<NegativeBalance>,
    ) -> Result<Self, DomainError> {
        if negative_balance.is_some() && !self.status.holds_movement() {
            return Err(DomainError::Invalid {
                field: "stock_status",
                message: "O saldo negativo do ticket não combina com a situação.".to_string(),
            });
        }
        self.negative_balance = negative_balance;
        Ok(self)
    }

    /// Restores the rollout flag of a ticket refused for lack of balance
    /// before the rule (ADR 0013, D6).
    pub fn with_repost_due(mut self, repost_due: bool) -> Self {
        self.repost_due = repost_due;
        self
    }

    pub fn status(&self) -> StockStatus {
        self.status
    }

    pub fn movement_id(&self) -> Option<Uuid> {
        self.movement_id
    }

    pub fn rejection(&self) -> Option<&str> {
        self.rejection.as_deref()
    }

    pub fn harvest_id(&self) -> Option<Uuid> {
        self.harvest_id
    }

    pub fn weight_grams(&self) -> Option<i64> {
        self.weight_grams
    }

    pub fn weight_kg(&self) -> Option<Decimal> {
        self.weight_grams.map(kilograms)
    }

    pub fn alerted_at(&self) -> Option<DateTime<Utc>> {
        self.alerted_at
    }

    pub fn negative_balance(&self) -> Option<NegativeBalance> {
        self.negative_balance
    }

    pub fn repost_due(&self) -> bool {
        self.repost_due
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TicketLinks {
    pub product_id: Option<Uuid>,
    pub producer: ParticipantLink,
    pub customer_id: Option<Uuid>,
    pub no_stock: bool,
    pub impurity_grams: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockRequest {
    pub kind: TicketStockKind,
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub counterparty_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub quantity_grams: i64,
    pub impurity_grams: Option<i64>,
    pub occurred_at: DateTime<Utc>,
}

pub struct TicketDraft {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub external_id: String,
    pub scale_code: String,
    pub direction: Direction,
    pub tare_weight_kg: i32,
    pub gross_weight_kg: i32,
    pub first_weighing_at: DateTime<Utc>,
    pub second_weighing_at: DateTime<Utc>,
    pub tractor_plate: Option<Plate>,
    pub trailer_plates: Vec<Plate>,
    pub product: Option<TicketProduct>,
    pub participants: Vec<Participant>,
    pub discounts: Vec<Discount>,
    pub third_party: bool,
    pub sent_fingerprint: String,
}

pub struct TicketRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub external_id: String,
    pub scale_code: String,
    pub direction: Direction,
    pub tare_weight_kg: i32,
    pub gross_weight_kg: i32,
    pub first_weighing_at: DateTime<Utc>,
    pub second_weighing_at: DateTime<Utc>,
    pub tractor_plate: Option<Plate>,
    pub trailer_plates: Vec<Plate>,
    pub product: Option<TicketProduct>,
    pub participants: Vec<Participant>,
    pub discounts: Vec<Discount>,
    pub third_party: bool,
    pub sent_fingerprint: String,
    pub last_sent_fingerprint: Option<String>,
    pub origin: TicketOrigin,
    pub corrections: Vec<TicketCorrection>,
    pub stock: TicketStock,
    pub scale_removals: Vec<ScaleRemoval>,
    pub scale_changes: Vec<ScaleChange>,
    pub last_presence_observed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub removal_reason: Option<String>,
    pub removed_by_user_id: Option<Uuid>,
    pub warns_single_discount: bool,
    pub warns_no_discount: bool,
    pub single_discount_approval: Option<SingleDiscountApproval>,
    pub warns_heavy_weight: bool,
    pub weight_check: Option<WeightCheck>,
    pub version: i32,
}

#[derive(Clone)]
pub struct ParticipantChange {
    pub partner_type: PartnerType,
    pub participant: Option<Participant>,
}

#[derive(Clone, Default)]
pub struct TicketChanges {
    pub scale_code: Option<String>,
    pub direction: Option<Direction>,
    pub tare_weight_kg: Option<i32>,
    pub gross_weight_kg: Option<i32>,
    pub first_weighing_at: Option<DateTime<Utc>>,
    pub second_weighing_at: Option<DateTime<Utc>>,
    pub tractor_plate: Option<Option<Plate>>,
    pub trailer_plates: Option<Vec<Plate>>,
    pub product: Option<Option<TicketProduct>>,
    pub participants: Vec<ParticipantChange>,
    pub discounts: Option<Vec<Discount>>,
    pub third_party: Option<bool>,
}

impl TicketChanges {
    fn without(mut self, fields: &[&str]) -> Self {
        for field in fields {
            match *field {
                "scale_code" => self.scale_code = None,
                "direction" => self.direction = None,
                "tare_weight_kg" => self.tare_weight_kg = None,
                "gross_weight_kg" => self.gross_weight_kg = None,
                "first_weighing_at" => self.first_weighing_at = None,
                "second_weighing_at" => self.second_weighing_at = None,
                "tractor_plate" => self.tractor_plate = None,
                "trailer_plates" => self.trailer_plates = None,
                "product" => self.product = None,
                "discounts" => self.discounts = None,
                "third_party" => self.third_party = None,
                participant => self
                    .participants
                    .retain(|change| participant_field(change.partner_type) != participant),
            }
        }
        self
    }
}

/// The scale's last version, its driver and its carrier aside, as far as its fingerprint tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastVersion {
    /// The one it sends now.
    AsSent,
    /// The ticket as it is: the scale had agreed with what a person corrected.
    AsTheTicket,
    /// Another one: only the history tells what a person corrected.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    scale_code: String,
    direction: Direction,
    tare_weight_kg: i32,
    gross_weight_kg: i32,
    first_weighing_at: DateTime<Utc>,
    second_weighing_at: DateTime<Utc>,
    tractor_plate: Option<Plate>,
    trailer_plates: Vec<Plate>,
    product: Option<TicketProduct>,
    participants: Vec<Participant>,
    discounts: Vec<Discount>,
    third_party: bool,
    sent_fingerprint: String,
    last_sent_fingerprint: Option<String>,
    origin: TicketOrigin,
    corrections: Vec<TicketCorrection>,
    stock: TicketStock,
    scale_removals: Vec<ScaleRemoval>,
    scale_changes: Vec<ScaleChange>,
    last_presence_observed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    removal_reason: Option<String>,
    removed_by_user_id: Option<Uuid>,
    warns_single_discount: bool,
    warns_no_discount: bool,
    single_discount_approval: Option<SingleDiscountApproval>,
    warns_heavy_weight: bool,
    weight_check: Option<WeightCheck>,
    version: i32,
}

pub enum Amendment<'a> {
    User(Uuid, &'a str),
    Scale,
    Fixed(CorrectionSource),
}

struct Edited {
    next: Ticket,
    changes: Vec<FieldChange>,
    moves: bool,
}

fn split_changes(ticket: &Ticket, changes: TicketChanges) -> (TicketChanges, TicketChanges) {
    let (tractor_waits, trailers_wait) = (
        ticket.keeps_plate("tractor_plate"),
        ticket.keeps_plate("trailer_plates"),
    );
    let (tractor_plate, trailer_plates) = (changes.tractor_plate, changes.trailer_plates);
    let mut now = TicketChanges {
        scale_code: changes.scale_code,
        first_weighing_at: changes.first_weighing_at,
        tractor_plate: tractor_plate.clone().filter(|_| !tractor_waits),
        trailer_plates: trailer_plates.clone().filter(|_| !trailers_wait),
        ..TicketChanges::default()
    };
    let mut stock = TicketChanges {
        direction: changes.direction,
        tare_weight_kg: changes.tare_weight_kg,
        gross_weight_kg: changes.gross_weight_kg,
        second_weighing_at: changes.second_weighing_at,
        tractor_plate: tractor_plate.filter(|_| tractor_waits),
        trailer_plates: trailer_plates.filter(|_| trailers_wait),
        third_party: changes.third_party,
        ..TicketChanges::default()
    };
    if let Some(product) = changes.product {
        let moves = product.as_ref().map(TicketProduct::alias_id)
            != ticket.product.as_ref().map(TicketProduct::alias_id);
        if moves {
            stock.product = Some(product);
        } else {
            now.product = Some(product);
        }
    }
    for change in changes.participants {
        let moves = moves_stock(change.partner_type)
            && ticket
                .participant(change.partner_type)
                .map(Participant::alias_id)
                != change.participant.as_ref().map(Participant::alias_id);
        if moves {
            stock.participants.push(change);
        } else {
            now.participants.push(change);
        }
    }
    if let Some(discounts) = changes.discounts {
        if discount_weights(&discounts) != discount_weights(&ticket.discounts) {
            stock.discounts = Some(discounts);
        } else {
            now.discounts = Some(discounts);
        }
    }
    (now, stock)
}

fn participant_field(partner_type: PartnerType) -> String {
    format!("participants.{}", partner_type.as_str())
}

fn discount_weights(discounts: &[Discount]) -> Vec<(Uuid, i64)> {
    discounts
        .iter()
        .map(|discount| (discount.alias_id, discount.weight_grams()))
        .collect()
}

fn check_body(
    tare_weight_kg: i32,
    gross_weight_kg: i32,
    first_weighing_at: DateTime<Utc>,
    second_weighing_at: DateTime<Utc>,
    participants: &[Participant],
    discounts: &[Discount],
) -> Result<(), DomainError> {
    check_weights(tare_weight_kg, gross_weight_kg)?;
    check_weighings(first_weighing_at, second_weighing_at)?;
    let mut types = HashSet::new();
    if !participants
        .iter()
        .all(|participant| types.insert(participant.partner_type))
    {
        return Err(repeated_participant());
    }
    let mut aliases = HashSet::new();
    if !discounts
        .iter()
        .all(|discount| aliases.insert(discount.alias_id))
    {
        return Err(repeated_discount());
    }
    check_discount_total(gross_weight_kg - tare_weight_kg, total_grams(discounts))
}

fn total_grams(discounts: &[Discount]) -> i64 {
    discounts.iter().fold(0, |total, discount| {
        total.saturating_add(discount.weight_grams())
    })
}

fn sorted(mut participants: Vec<Participant>) -> Vec<Participant> {
    participants.sort_by_key(|participant| rank(participant.partner_type));
    participants
}

impl Ticket {
    pub fn new(draft: TicketDraft) -> Result<Self, DomainError> {
        let first_weighing_at = moment(draft.first_weighing_at);
        let second_weighing_at = moment(draft.second_weighing_at);
        check_body(
            draft.tare_weight_kg,
            draft.gross_weight_kg,
            first_weighing_at,
            second_weighing_at,
            &draft.participants,
            &draft.discounts,
        )?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            scale_id: draft.scale_id,
            external_id: EXTERNAL_ID.required(&draft.external_id)?,
            scale_code: SCALE_CODE.required(&draft.scale_code)?,
            direction: draft.direction,
            tare_weight_kg: draft.tare_weight_kg,
            gross_weight_kg: draft.gross_weight_kg,
            first_weighing_at,
            second_weighing_at,
            tractor_plate: draft.tractor_plate,
            trailer_plates: draft.trailer_plates,
            product: draft.product,
            participants: sorted(draft.participants),
            discounts: draft.discounts,
            third_party: draft.third_party,
            sent_fingerprint: draft.sent_fingerprint,
            last_sent_fingerprint: None,
            origin: TicketOrigin::Scale,
            corrections: Vec::new(),
            stock: TicketStock::skipped(),
            scale_removals: Vec::new(),
            scale_changes: Vec::new(),
            last_presence_observed_at: None,
            created_at: moment(Utc::now()),
            deleted_at: None,
            removal_reason: None,
            removed_by_user_id: None,
            warns_single_discount: true,
            warns_no_discount: true,
            single_discount_approval: None,
            warns_heavy_weight: true,
            weight_check: None,
            version: 0,
        })
    }

    pub fn restore(record: TicketRecord) -> Result<Self, DomainError> {
        check_body(
            record.tare_weight_kg,
            record.gross_weight_kg,
            record.first_weighing_at,
            record.second_weighing_at,
            &record.participants,
            &record.discounts,
        )?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            scale_id: record.scale_id,
            external_id: EXTERNAL_ID.required(&record.external_id)?,
            scale_code: SCALE_CODE.required(&record.scale_code)?,
            direction: record.direction,
            tare_weight_kg: record.tare_weight_kg,
            gross_weight_kg: record.gross_weight_kg,
            first_weighing_at: record.first_weighing_at,
            second_weighing_at: record.second_weighing_at,
            tractor_plate: record.tractor_plate,
            trailer_plates: record.trailer_plates,
            product: record.product,
            participants: sorted(record.participants),
            discounts: record.discounts,
            third_party: record.third_party,
            sent_fingerprint: record.sent_fingerprint,
            last_sent_fingerprint: record.last_sent_fingerprint,
            origin: record.origin,
            corrections: record.corrections,
            stock: record.stock,
            scale_removals: record.scale_removals,
            scale_changes: record.scale_changes,
            last_presence_observed_at: record.last_presence_observed_at,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
            removal_reason: record.removal_reason,
            removed_by_user_id: record.removed_by_user_id,
            warns_single_discount: record.warns_single_discount,
            warns_no_discount: record.warns_no_discount,
            single_discount_approval: record.single_discount_approval,
            warns_heavy_weight: record.warns_heavy_weight,
            weight_check: record.weight_check,
            version: record.version,
        })
    }

    pub fn new_manual(
        id: Uuid,
        draft: TicketDraft,
        manual: ManualTicketData,
    ) -> Result<Self, DomainError> {
        let mut ticket = Self::new(TicketDraft {
            external_id: manual.code(),
            scale_code: manual.code(),
            third_party: false,
            ..draft
        })?;
        ticket.id = id;
        ticket.origin = TicketOrigin::Manual(Box::new(manual));
        Ok(ticket)
    }

    pub fn origin(&self) -> &TicketOrigin {
        &self.origin
    }

    pub fn manual(&self) -> Option<&ManualTicketData> {
        self.origin.manual()
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn scale_id(&self) -> Uuid {
        self.scale_id
    }

    pub fn external_id(&self) -> &str {
        &self.external_id
    }

    pub fn scale_code(&self) -> &str {
        &self.scale_code
    }

    pub fn direction(&self) -> Direction {
        self.direction
    }

    pub fn tare_weight_kg(&self) -> i32 {
        self.tare_weight_kg
    }

    pub fn gross_weight_kg(&self) -> i32 {
        self.gross_weight_kg
    }

    pub fn net_weight_kg(&self) -> i32 {
        self.gross_weight_kg - self.tare_weight_kg
    }

    pub fn discount_weight_grams(&self) -> i64 {
        total_grams(&self.discounts)
    }

    pub fn discount_weight_kg(&self) -> Decimal {
        kilograms(self.discount_weight_grams())
    }

    pub fn final_weight_grams(&self) -> i64 {
        i64::from(self.net_weight_kg()) * 1000 - self.discount_weight_grams()
    }

    pub fn final_weight_kg(&self) -> Decimal {
        kilograms(self.final_weight_grams())
    }

    pub fn first_weighing_at(&self) -> DateTime<Utc> {
        self.first_weighing_at
    }

    pub fn second_weighing_at(&self) -> DateTime<Utc> {
        self.second_weighing_at
    }

    pub fn tractor_plate(&self) -> Option<&Plate> {
        self.tractor_plate.as_ref()
    }

    pub fn trailer_plates(&self) -> &[Plate] {
        &self.trailer_plates
    }

    pub fn product(&self) -> Option<&TicketProduct> {
        self.product.as_ref()
    }

    pub fn participants(&self) -> &[Participant] {
        &self.participants
    }

    pub fn participant(&self, partner_type: PartnerType) -> Option<&Participant> {
        self.participants
            .iter()
            .find(|participant| participant.partner_type == partner_type)
    }

    pub fn discounts(&self) -> &[Discount] {
        &self.discounts
    }

    /// `false` on a ticket registered before the warning existed.
    pub fn warns_single_discount(&self) -> bool {
        self.warns_single_discount
    }

    /// An inbound ticket with exactly one kind of discount above 0 kg.
    pub fn has_single_discount(&self) -> bool {
        self.warns_single_discount
            && self.direction == Direction::Inbound
            && self.discounts_above_zero() == 1
    }

    fn discounts_above_zero(&self) -> usize {
        self.discounts
            .iter()
            .filter(|discount| discount.weight_grams() > 0)
            .count()
    }

    /// `false` on a ticket registered before the warning existed.
    pub fn warns_no_discount(&self) -> bool {
        self.warns_no_discount
    }

    /// An inbound ticket that goes to the stock with no discount above 0 kg.
    pub fn has_no_discount(&self) -> bool {
        self.warns_no_discount
            && self.direction == Direction::Inbound
            && self.stock.status() != StockStatus::Skipped
            && self.discounts_above_zero() == 0
    }

    /// One discount only, or none on a product that usually has them (`expects_discounts`).
    pub fn has_discount_to_check(&self, expects_discounts: bool) -> bool {
        self.has_single_discount() || (expects_discounts && self.has_no_discount())
    }

    pub fn single_discount_approval(&self) -> Option<&SingleDiscountApproval> {
        self.single_discount_approval.as_ref()
    }

    pub fn discount_check_waits(&self, expects_discounts: bool) -> bool {
        self.has_discount_to_check(expects_discounts) && self.single_discount_approval.is_none()
    }

    pub fn approve_single_discount(
        &mut self,
        user_id: Uuid,
        reason: Reason,
        at: DateTime<Utc>,
        expects_discounts: bool,
    ) -> Result<(), DomainError> {
        if !self.discount_check_waits(expects_discounts) {
            return Err(rule(
                "single_discount_not_waiting",
                "Este ticket não tem desconto para conferir.",
            ));
        }
        self.single_discount_approval = Some(SingleDiscountApproval {
            at: moment(at),
            user_id,
            reason: reason.as_str().to_string(),
        });
        Ok(())
    }

    /// `false` on a ticket registered before the warning existed, until its gross weight changes.
    pub fn warns_heavy_weight(&self) -> bool {
        self.warns_heavy_weight
    }

    /// A scale ticket with a gross weight of 60 t or more; a manual one is confirmed when typed.
    pub fn has_heavy_weight(&self) -> bool {
        self.warns_heavy_weight
            && self.manual().is_none()
            && self.gross_weight_kg >= MANUAL_GROSS_CONFIRM_FROM_KG
    }

    /// The last check as saved, even when the gross weight changed after it.
    pub fn saved_weight_check(&self) -> Option<&WeightCheck> {
        self.weight_check.as_ref()
    }

    /// The check of the gross weight the ticket has now.
    pub fn weight_check(&self) -> Option<&WeightCheck> {
        self.weight_check
            .as_ref()
            .filter(|check| check.gross_weight_kg == self.gross_weight_kg)
    }

    pub fn weight_check_waits(&self) -> bool {
        self.has_heavy_weight() && self.weight_check().is_none()
    }

    /// `seen_kg` is the weight the person looked at: a ticket whose weight changed meanwhile
    /// is not checked by who saw the old one.
    pub fn check_weight(
        &mut self,
        user_id: Uuid,
        seen_kg: i32,
        at: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        if seen_kg != self.gross_weight_kg {
            return Err(rule(
                "weight_changed",
                "O peso deste ticket mudou. Confira o novo peso.",
            ));
        }
        if !self.weight_check_waits() {
            return Err(rule(
                "weight_check_not_waiting",
                "Este ticket não tem peso para conferir.",
            ));
        }
        self.weight_check = Some(WeightCheck {
            at: moment(at),
            user_id,
            gross_weight_kg: seen_kg,
        });
        Ok(())
    }

    pub fn third_party(&self) -> bool {
        self.third_party
    }

    pub fn sent_fingerprint(&self) -> &str {
        &self.sent_fingerprint
    }

    pub fn last_sent_fingerprint(&self) -> Option<&str> {
        self.last_sent_fingerprint.as_deref()
    }

    pub fn was_sent_as(&self, fingerprint: &str) -> bool {
        self.sent_fingerprint == fingerprint
            || self.last_sent_fingerprint.as_deref() == Some(fingerprint)
    }

    pub fn was_last_sent_as(&self, fingerprint: &str) -> bool {
        self.last_sent_fingerprint
            .as_deref()
            .unwrap_or(&self.sent_fingerprint)
            == fingerprint
    }

    pub fn corrections(&self) -> &[TicketCorrection] {
        &self.corrections
    }

    pub fn is_corrected(&self) -> bool {
        self.corrections
            .iter()
            .any(|correction| correction.source.marks_corrected())
    }

    fn corrected_by_hand(&self) -> bool {
        self.corrections
            .iter()
            .any(|correction| correction.source == CorrectionSource::User)
    }

    fn field_corrected_by_hand(&self, field: &str) -> bool {
        self.corrections.iter().any(|correction| {
            correction.source == CorrectionSource::User
                && correction.fields.iter().any(|corrected| corrected == field)
        })
    }

    /// A plate a person corrected on a ticket never posted: the scale's one waits for "Aceitar".
    fn keeps_plate(&self, field: &str) -> bool {
        !self.was_ever_posted() && self.field_corrected_by_hand(field)
    }

    /// The driver or the carrier a person chose, or took off.
    pub fn transport_set_by_hand(&self, partner_type: PartnerType) -> bool {
        matches!(partner_type, PartnerType::Driver | PartnerType::Carrier)
            && self.field_corrected_by_hand(&participant_field(partner_type))
    }

    /// What the scale really changed. A field a person corrected, sent again as the scale had it,
    /// stays as the person left it, and so does a whole change a person refused, until the scale
    /// agrees with the ticket. Weights, times and discounts that don't hold together without theirs
    /// come whole. When the scale goes back on a change still waiting, what that version had filled
    /// in goes back too.
    pub fn news_of(
        &self,
        sent: TicketChanges,
        last_version: LastVersion,
    ) -> Result<TicketChanges, DomainError> {
        let changes = self.edit(sent.clone())?.changes;
        let only_transport =
            last_version == LastVersion::AsSent && self.pending_scale_change().is_none();
        let mut repeated: Vec<&str> = changes
            .iter()
            .filter(|change| {
                (only_transport && !change.is_driver_or_carrier())
                    || self.repeats_what_was_corrected(change, last_version)
                    || (last_version != LastVersion::AsTheTicket
                        && self.repeats_what_was_refused(change, &changes))
            })
            .map(|change| change.field.as_str())
            .collect();
        let news = sent.clone().without(&repeated);
        let next = self.edit(news.clone())?.next;
        let holds_together = check_body(
            next.tare_weight_kg,
            next.gross_weight_kg,
            next.first_weighing_at,
            next.second_weighing_at,
            &next.participants,
            &next.discounts,
        )
        .is_ok();
        if holds_together {
            return Ok(news);
        }
        repeated.retain(|field| !CHECKED_TOGETHER.contains(field));
        Ok(sent.without(&repeated))
    }

    /// What enters without asking repeats any value people replaced, or it would be written over the
    /// last one they typed. Another field repeats only the scale's own: a weight typed and replaced
    /// may be the one the scale really changes to now, and it waits for a person.
    fn repeats_what_was_corrected(&self, sent: &FieldChange, last_version: LastVersion) -> bool {
        let mut since_the_scale = self
            .corrections
            .iter()
            .rev()
            .filter(|correction| correction.fields.contains(&sent.field))
            .take_while(|correction| correction.source == CorrectionSource::User);
        let replaced = |correction: &TicketCorrection| {
            correction.changes.iter().flatten().any(|corrected| {
                corrected.field == sent.field && corrected.before.repeats(&sent.after)
            })
        };
        match last_version {
            LastVersion::AsSent => since_the_scale.next().is_some(),
            LastVersion::AsTheTicket => false,
            LastVersion::Unknown if self.already_waits(sent) => false,
            LastVersion::Unknown if sent.enters_without_asking() => since_the_scale.any(replaced),
            LastVersion::Unknown => since_the_scale.last().is_some_and(replaced),
        }
    }

    fn already_waits(&self, sent: &FieldChange) -> bool {
        self.pending_scale_change().is_some_and(|change| {
            change
                .changes()
                .iter()
                .any(|waiting| waiting.field == sent.field && waiting.after.repeats(&sent.after))
        })
    }

    /// The last decision on the field was "Manter como está", and the same change comes whole.
    fn repeats_what_was_refused(&self, sent: &FieldChange, all: &[FieldChange]) -> bool {
        self.scale_changes
            .iter()
            .rev()
            .filter(|change| change.status() != ScaleChangeStatus::Superseded)
            .find(|change| {
                change
                    .changes()
                    .iter()
                    .any(|decided| decided.field == sent.field)
            })
            .is_some_and(|change| {
                change.status() == ScaleChangeStatus::Declined
                    && change
                        .changes()
                        .iter()
                        .all(|refused| all.iter().any(|change| change.same_as(refused)))
            })
    }

    pub fn scale_changes(&self) -> &[ScaleChange] {
        &self.scale_changes
    }

    pub fn pending_scale_change(&self) -> Option<&ScaleChange> {
        self.scale_changes
            .iter()
            .find(|change| !change.is_resolved())
    }

    fn pending_scale_change_mut(&mut self) -> Result<&mut ScaleChange, DomainError> {
        self.scale_changes
            .iter_mut()
            .find(|change| !change.is_resolved())
            .ok_or_else(change_not_in_review)
    }

    pub fn latest_scale_change(&self) -> Option<&ScaleChange> {
        self.scale_changes
            .iter()
            .rev()
            .find(|change| change.status() != ScaleChangeStatus::Superseded)
    }

    pub fn pinned_harvest(&self) -> Option<Option<Uuid>> {
        self.stock
            .posted_harvest
            .or(self.stock.harvest_id.map(Some))
    }

    pub fn awaits_scale_change_resolution(&self) -> bool {
        self.pending_scale_change()
            .is_some_and(|change| change.status() == ScaleChangeStatus::Open)
    }

    pub fn check_scale_change_links(
        &mut self,
        links: Vec<TicketLink>,
        at: DateTime<Utc>,
    ) -> Option<ScaleChange> {
        let change = self
            .scale_changes
            .iter_mut()
            .find(|change| !change.is_resolved())?;
        change.check_links(links, at).then(|| change.clone())
    }

    pub fn was_ever_posted(&self) -> bool {
        self.stock.was_ever_posted()
    }

    pub fn hold_scale_change(
        &mut self,
        fingerprint: &str,
        event_id: Option<&str>,
        changes: TicketChanges,
        date_harvest: Option<Option<Uuid>>,
        changed_at_scale_at: Option<DateTime<Utc>>,
        at: DateTime<Utc>,
    ) -> Result<bool, DomainError> {
        let (now, stock) = split_changes(self, changes);
        let mut wrote = self
            .amend(Amendment::Scale, now, IN_STOCK_RESEND)?
            .is_some();
        let edited = self.edit(stock)?;
        check_body(
            edited.next.tare_weight_kg,
            edited.next.gross_weight_kg,
            edited.next.first_weighing_at,
            edited.next.second_weighing_at,
            &edited.next.participants,
            &edited.next.discounts,
        )?;
        if edited.changes.is_empty() {
            return Ok(wrote);
        }
        let second_weighing_at = self.second_weighing_at;
        let detected = DetectedChange {
            fingerprint,
            event_id,
            changes: edited.changes,
            date_harvest,
            changed_at_scale_at: changed_at_scale_at.filter(|at| *at >= second_weighing_at),
            at,
        };
        let since = moment(at) - CHANGE_WINDOW;
        let opened_today = self
            .scale_changes
            .iter()
            .filter(|change| change.created_at() > since)
            .count();
        match self
            .scale_changes
            .iter_mut()
            .find(|change| !change.is_resolved())
        {
            Some(pending)
                if pending.status() == ScaleChangeStatus::Reverting
                    || pending.fingerprint() == fingerprint => {}
            Some(pending) if pending.same_changes(&detected.changes) => {
                wrote |= pending.refingerprint(fingerprint, event_id);
            }
            Some(pending) if opened_today >= MAX_CHANGES_PER_DAY => {
                wrote |= pending.refresh(detected);
            }
            Some(pending) => {
                pending.supersede();
                self.scale_changes.push(ScaleChange::detected(detected));
                wrote = true;
            }
            None => {
                self.scale_changes.push(ScaleChange::detected(detected));
                wrote = true;
            }
        }
        Ok(wrote)
    }

    fn close_scale_change_by_import(&mut self, fingerprint: &str, at: DateTime<Utc>) {
        let mut applied = None;
        if let Some(change) = self
            .scale_changes
            .iter_mut()
            .find(|change| !change.is_resolved())
            && change.close_by_import(fingerprint, at)
            && change.status() == ScaleChangeStatus::Applied
        {
            applied = Some(change.id());
        }
        if let Some(id) = applied {
            self.tag_last_correction(id);
        }
    }

    fn tag_last_correction(&mut self, scale_change_id: Uuid) {
        if let Some(correction) = self.corrections.last_mut() {
            correction.scale_change_id = Some(scale_change_id);
        }
    }

    pub fn supersede_scale_change(&mut self) -> Option<ScaleChange> {
        let change = self
            .scale_changes
            .iter_mut()
            .find(|change| !change.is_resolved())?;
        change.supersede().then(|| change.clone())
    }

    pub fn send_scale_change_to_review(
        &mut self,
        reasons: &[ReviewReason],
        links: Vec<TicketLink>,
        at: DateTime<Utc>,
    ) -> Option<ScaleChange> {
        let change = self
            .scale_changes
            .iter_mut()
            .find(|change| !change.is_resolved())?;
        change
            .send_to_review(reasons, links, at)
            .then(|| change.clone())
    }

    pub fn revert_for_scale_change(
        &mut self,
        at: DateTime<Utc>,
    ) -> Result<Option<Uuid>, DomainError> {
        if self.stock.status != StockStatus::Posted || !self.awaits_scale_change_resolution() {
            return Ok(None);
        }
        let movement_id = self.revert()?;
        if let Ok(change) = self.pending_scale_change_mut() {
            change.revert_automatically(at);
        }
        Ok(Some(movement_id))
    }

    pub fn decline_scale_change(
        &mut self,
        user_id: Uuid,
        reason: &Reason,
        at: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        let change = self.pending_scale_change_mut()?;
        change.decline(user_id, reason, at)?;
        let fingerprint = change.fingerprint().to_string();
        self.last_sent_fingerprint = Some(fingerprint);
        Ok(())
    }

    pub fn apply_scale_change_in_review(
        &mut self,
        user_id: Uuid,
        reason: &Reason,
        at: DateTime<Utc>,
    ) -> Result<Option<Uuid>, DomainError> {
        self.ensure_not_held_by_scale_removal()?;
        self.pending_scale_change_mut()?.ensure_in_review()?;
        match self.stock.status {
            StockStatus::Requested => Err(rule(
                "ticket_not_posted",
                "Só um ticket lançado no estoque pode ter o lançamento desfeito.",
            )),
            StockStatus::Posted => {
                let movement_id = self.revert()?;
                self.pending_scale_change_mut()?
                    .request_reversal(user_id, reason, at)?;
                Ok(Some(movement_id))
            }
            StockStatus::ReversalRequested => {
                self.pending_scale_change_mut()?
                    .request_reversal(user_id, reason, at)?;
                Ok(None)
            }
            StockStatus::Skipped
            | StockStatus::AwaitingLinks
            | StockStatus::Rejected
            | StockStatus::Reverted => {
                self.pending_scale_change_mut()?
                    .apply_now(user_id, reason, at)?;
                Ok(None)
            }
        }
    }

    pub fn finish_scale_change_reversal(&mut self, at: DateTime<Utc>) -> Option<ScaleChange> {
        let held = self.held_by_scale_removal();
        let change = self
            .scale_changes
            .iter_mut()
            .find(|change| change.status() == ScaleChangeStatus::Reverting)?;
        if held {
            change.supersede();
        } else {
            change.finish_reversal(at);
        }
        Some(change.clone())
    }

    pub fn refuse_scale_change_reversal(
        &mut self,
        code: &str,
        at: DateTime<Utc>,
    ) -> Option<ScaleChange> {
        let change = self
            .scale_changes
            .iter_mut()
            .find(|change| change.status() == ScaleChangeStatus::Reverting)?;
        change.refuse_reversal(code, at).then(|| change.clone())
    }

    pub fn apply_scale_change_values(
        &mut self,
        change: &ScaleChange,
        changes: TicketChanges,
    ) -> Result<(), DomainError> {
        let source = if change.automatic() {
            CorrectionSource::ScaleRedo
        } else {
            CorrectionSource::Scale
        };
        if self
            .amend(Amendment::Fixed(source), changes, IN_STOCK_RESEND)?
            .is_some()
        {
            self.tag_last_correction(change.id());
        }
        self.last_sent_fingerprint = Some(change.fingerprint().to_string());
        Ok(())
    }

    pub fn repost_scale_change(
        &mut self,
        links: &TicketLinks,
    ) -> Result<Option<StockRequest>, DomainError> {
        match self.stock.status {
            StockStatus::Reverted | StockStatus::Rejected => {
                let harvest_id = self.pinned_harvest().unwrap_or(self.stock.harvest_id);
                self.repost(harvest_id, links)
            }
            StockStatus::Skipped | StockStatus::AwaitingLinks => Ok(self.restock(links)),
            StockStatus::Requested | StockStatus::Posted | StockStatus::ReversalRequested => {
                Ok(None)
            }
        }
    }

    pub fn stock(&self) -> &TicketStock {
        &self.stock
    }

    pub fn scale_removals(&self) -> &[ScaleRemoval] {
        &self.scale_removals
    }

    pub fn pending_scale_removal(&self) -> Option<&ScaleRemoval> {
        self.scale_removals
            .iter()
            .find(|removal| !removal.is_returned())
    }

    pub fn latest_scale_removal(&self) -> Option<&ScaleRemoval> {
        self.scale_removals.last()
    }

    fn pending_scale_removal_mut(
        &mut self,
        missing: fn() -> DomainError,
    ) -> Result<&mut ScaleRemoval, DomainError> {
        self.scale_removals
            .iter_mut()
            .find(|removal| !removal.is_returned())
            .ok_or_else(missing)
    }

    pub fn held_by_scale_removal(&self) -> bool {
        self.pending_scale_removal()
            .is_some_and(ScaleRemoval::holds_the_ticket)
    }

    #[cfg(test)]
    pub fn last_presence_observed_at(&self) -> Option<DateTime<Utc>> {
        self.last_presence_observed_at
    }

    pub fn report_presence(
        &self,
        report: &SettledReport,
        gates: &ReviewGates,
        now: DateTime<Utc>,
    ) -> Result<PresenceStep, DomainError> {
        report.check_floor(self.created_at)?;
        let t = report.observed_at();
        if self.last_presence_observed_at.is_some_and(|mark| t <= mark) {
            return Ok(PresenceStep::Ignored);
        }
        let now = moment(now);
        match (self.pending_scale_removal(), report.present()) {
            (None, false) => {
                let opened_today = self
                    .scale_removals
                    .iter()
                    .filter(|removal| removal.created_at() > now - REMOVAL_WINDOW)
                    .count();
                if opened_today >= MAX_REMOVALS_PER_DAY {
                    return Ok(PresenceStep::Limited);
                }
                let mut removal = ScaleRemoval::detected(
                    t,
                    report.removed_at_scale_at(),
                    report.origin(),
                    gates.reasons(report, self.second_weighing_at, now),
                    now,
                );
                if removal.status() == ScaleRemovalStatus::InReview && self.review_notice_due(now) {
                    removal.mark_notified(now);
                }
                Ok(PresenceStep::Opened {
                    mark: t,
                    removal: Box::new(removal),
                })
            }
            (None, true) => Ok(PresenceStep::Moved {
                mark: t,
                kept_noop: false,
            }),
            (Some(removal), false) if removal.is_back_in_review() => {
                let mut after = removal.clone();
                after.delete_again(t);
                Ok(PresenceStep::DeletedAgain {
                    mark: t,
                    before: Box::new(removal.clone()),
                    after: Box::new(after),
                })
            }
            (Some(removal), false) => Ok(PresenceStep::Moved {
                mark: t,
                kept_noop: removal.status() == ScaleRemovalStatus::Kept,
            }),
            (Some(removal), true) if removal.is_back_in_review() => Ok(PresenceStep::Moved {
                mark: t,
                kept_noop: false,
            }),
            (Some(removal), true) => {
                let mut after = removal.clone();
                after.give_back(t)?;
                if after.status() == ScaleRemovalStatus::InReview
                    && removal.status() != ScaleRemovalStatus::InReview
                    && self.review_notice_due(now)
                {
                    after.mark_notified(now);
                }
                Ok(PresenceStep::Returned {
                    mark: t,
                    before: Box::new(removal.clone()),
                    after: Box::new(after),
                })
            }
        }
    }

    #[cfg(test)]
    pub fn apply_presence(&mut self, step: &PresenceStep) {
        match step {
            PresenceStep::Ignored | PresenceStep::Limited => {}
            PresenceStep::Moved { mark, .. } => self.last_presence_observed_at = Some(*mark),
            PresenceStep::Opened { mark, removal } => {
                self.last_presence_observed_at = Some(*mark);
                self.scale_removals.push((**removal).clone());
            }
            PresenceStep::Returned { mark, after, .. }
            | PresenceStep::DeletedAgain { mark, after, .. } => {
                self.last_presence_observed_at = Some(*mark);
                if let Some(stored) = self
                    .scale_removals
                    .iter_mut()
                    .find(|removal| removal.id() == after.id())
                {
                    *stored = (**after).clone();
                }
            }
        }
    }

    fn change_removal(
        &mut self,
        missing: fn() -> DomainError,
        change: impl FnOnce(&mut ScaleRemoval) -> Result<(), DomainError>,
    ) -> Result<RemovalChange, DomainError> {
        let removal = self.pending_scale_removal_mut(missing)?;
        let before = removal.clone();
        let mut after = removal.clone();
        change(&mut after)?;
        *removal = after.clone();
        Ok(RemovalChange { before, after })
    }

    pub fn ensure_scale_removal_in(
        &self,
        statuses: &[ScaleRemovalStatus],
    ) -> Result<(), DomainError> {
        match self.pending_scale_removal() {
            Some(removal) if statuses.contains(&removal.status()) => Ok(()),
            _ => Err(not_in_review()),
        }
    }

    pub fn keep_scale_removal(
        &mut self,
        user_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<RemovalChange, DomainError> {
        self.change_removal(not_in_review, |removal| removal.keep(user_id, at))
    }

    pub fn set_scale_removal_reason(
        &mut self,
        reason: DeletionReason,
        user_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<Option<RemovalChange>, DomainError> {
        let mut changed = false;
        let change = self.change_removal(not_open, |removal| {
            changed = removal.set_reason(reason, EventActor::user(user_id), at)?;
            Ok(())
        })?;
        Ok(changed.then_some(change))
    }

    pub fn revert_scale_removal(
        &mut self,
        user_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<RemovalReversal, DomainError> {
        self.pending_scale_removal_mut(not_in_review)?
            .ensure_in_review()?;
        let (reversal, movement_id) = match self.stock.status {
            StockStatus::Posted => (ReviewReversal::Request, Some(self.revert()?)),
            StockStatus::ReversalRequested => (ReviewReversal::Request, None),
            StockStatus::Requested => {
                return Err(rule(
                    "ticket_not_posted",
                    "Só um ticket lançado no estoque pode ter o lançamento desfeito.",
                ));
            }
            StockStatus::Skipped | StockStatus::AwaitingLinks | StockStatus::Rejected => {
                (ReviewReversal::NotInStock, None)
            }
            StockStatus::Reverted => (ReviewReversal::AlreadyReversed, None),
        };
        let change = self.change_removal(not_in_review, |removal| {
            removal.revert_in_review(reversal, user_id, at)
        })?;
        Ok(RemovalReversal {
            change,
            movement_id,
        })
    }

    pub fn settle_scale_removal_reversal(
        &mut self,
        refusal: Option<&str>,
        at: DateTime<Utc>,
    ) -> Option<RemovalChange> {
        let removal = self
            .scale_removals
            .iter_mut()
            .find(|removal| removal.status() == ScaleRemovalStatus::Reverting)?;
        let before = removal.clone();
        let moved = match refusal {
            None => removal.finish_reversal(at),
            Some(code) => removal.refuse_reversal(code, at),
        };
        moved.then(|| RemovalChange {
            before,
            after: removal.clone(),
        })
    }

    pub fn review_notice_due(&self, now: DateTime<Utc>) -> bool {
        !self
            .scale_removals
            .iter()
            .map(|removal| removal.notified_at())
            .chain(self.scale_changes.iter().map(ScaleChange::notified_at))
            .any(|notified| notified.is_some_and(|at| at > now - NOTICE_WINDOW))
    }

    pub fn notify_scale_change_review(&mut self, now: DateTime<Utc>) -> bool {
        let due = self.review_notice_due(now);
        match self
            .scale_changes
            .iter_mut()
            .find(|change| !change.is_resolved())
        {
            Some(change) if due && change.status() == ScaleChangeStatus::InReview => {
                change.mark_notified(now);
                true
            }
            _ => false,
        }
    }

    pub fn notify_scale_review(&mut self, now: DateTime<Utc>) -> bool {
        let due = self.review_notice_due(now);
        match self
            .scale_removals
            .iter_mut()
            .find(|removal| !removal.is_returned())
        {
            Some(removal) if due && removal.status() == ScaleRemovalStatus::InReview => {
                removal.mark_notified(now);
                true
            }
            _ => false,
        }
    }

    pub fn awaits_scale_resolution(&self) -> bool {
        self.pending_scale_removal().is_some_and(|removal| {
            removal.status() == ScaleRemovalStatus::Open || removal.owes_links_recheck()
        })
    }

    pub fn stock_in_flight(&self) -> bool {
        matches!(
            self.stock.status,
            StockStatus::Requested | StockStatus::ReversalRequested
        )
    }

    pub fn resolve_scale_removal(
        &mut self,
        links: Vec<TicketLink>,
        gates: &[ReviewReason],
        at: DateTime<Utc>,
    ) -> Result<Option<RemovalReversal>, DomainError> {
        let open = self
            .pending_scale_removal()
            .is_some_and(|removal| removal.status() == ScaleRemovalStatus::Open);
        if !open || self.stock_in_flight() {
            return Ok(None);
        }
        let mut movement_id = None;
        let mut reasons = gates.to_vec();
        if !links.is_empty() {
            reasons.push(ReviewReason::Linked);
        }
        let change = if !reasons.is_empty() {
            self.change_removal(not_open, |removal| {
                removal.send_to_review(&reasons, links, at);
                Ok(())
            })?
        } else {
            let stock = match self.stock.status {
                StockStatus::Posted => None,
                StockStatus::Reverted => Some(OutOfStock::AlreadyReversed),
                StockStatus::Skipped | StockStatus::AwaitingLinks | StockStatus::Rejected => {
                    Some(OutOfStock::NotInStock)
                }
                StockStatus::Requested | StockStatus::ReversalRequested => return Ok(None),
            };
            match stock {
                None => {
                    movement_id = Some(self.revert()?);
                    self.change_removal(not_open, |removal| {
                        removal.revert_automatically(at);
                        Ok(())
                    })?
                }
                Some(stock) => self.change_removal(not_open, |removal| {
                    removal.exclude_automatically(stock, at);
                    Ok(())
                })?,
            }
        };
        Ok(Some(RemovalReversal {
            change,
            movement_id,
        }))
    }

    pub fn recheck_scale_removal_links(
        &mut self,
        links: Vec<TicketLink>,
        at: DateTime<Utc>,
    ) -> Option<RemovalChange> {
        let owed = self
            .pending_scale_removal()
            .is_some_and(ScaleRemoval::owes_links_recheck);
        if !owed {
            return None;
        }
        self.change_removal(not_open, |removal| {
            removal.recheck_links(links, at);
            Ok(())
        })
        .ok()
    }

    /// None when the stock had refused the system's reversal: the ticket stayed posted, so the
    /// reversal answered now is a person's.
    pub fn review_after_return(&mut self, at: DateTime<Utc>) -> Option<RemovalChange> {
        if self.stock.rejection.is_some() {
            return None;
        }
        let latest = self.scale_removals.last_mut()?;
        let before = latest.clone();
        latest.review_after_return(at).then(|| RemovalChange {
            before,
            after: latest.clone(),
        })
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    /// `None` on a ticket removed before the reason was asked.
    pub fn removal_reason(&self) -> Option<&str> {
        self.removal_reason.as_deref()
    }

    pub fn removed_by_user_id(&self) -> Option<Uuid> {
        self.removed_by_user_id
    }

    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn version(&self) -> i32 {
        self.version
    }

    /// What the ticket would ask of the stock if it were sent now. It changes nothing.
    pub fn stock_request(&self, links: &TicketLinks) -> Result<StockRequest, StockStatus> {
        let mut sent = self.clone();
        sent.send_to_stock(links).ok_or(sent.stock.status)
    }

    fn send_to_stock(&mut self, links: &TicketLinks) -> Option<StockRequest> {
        self.stock.rejection = None;
        self.stock.negative_balance = None;
        let quantity_grams = self.final_weight_grams();
        if self.stock.do_not_post.is_some()
            || self.third_party
            || links.no_stock
            || self.product.is_none()
            || quantity_grams <= 0
        {
            self.stock.status = StockStatus::Skipped;
            return None;
        }
        let producer = self.participant(PartnerType::Producer).is_some();
        let (Some(product_id), true) = (links.product_id, producer && links.producer.is_linked())
        else {
            self.stock.status = StockStatus::AwaitingLinks;
            return None;
        };
        if let Some(code) = self.approval_missing() {
            self.stock.status = StockStatus::Rejected;
            self.stock.rejection = Some(code.to_string());
            self.stock.weight_grams = None;
            return None;
        }
        self.stock.status = StockStatus::Requested;
        self.stock.weight_grams = Some(quantity_grams);
        self.stock.posted_harvest = None;
        Some(StockRequest {
            kind: self.direction.stock_kind(),
            product_id,
            owner_id: links.producer.partner_id(),
            counterparty_id: match self.direction {
                Direction::Outbound => links.customer_id,
                Direction::Inbound => None,
            },
            harvest_id: self.stock.harvest_id,
            quantity_grams,
            impurity_grams: links.impurity_grams,
            occurred_at: self.second_weighing_at,
        })
    }

    pub fn admit(&mut self, links: &TicketLinks) -> Option<StockRequest> {
        self.send_to_stock(links)
    }

    pub fn admit_in_harvest(
        &mut self,
        harvest_id: Option<Uuid>,
        links: &TicketLinks,
    ) -> Option<StockRequest> {
        self.stock.harvest_id = harvest_id;
        self.send_to_stock(links)
    }

    /// The ticket as `admit_in_harvest` left it, without what the stock answered since.
    pub fn without_stock_answers(mut self, harvest_id: Option<Uuid>, links: &TicketLinks) -> Self {
        self.stock = TicketStock::skipped();
        if let TicketOrigin::Manual(manual) = &mut self.origin
            && manual.approval.is_required()
        {
            manual.approval = ManualApproval::Waiting;
        }
        self.admit_in_harvest(harvest_id, links);
        self
    }

    pub fn request_stock(&mut self, links: &TicketLinks) -> Option<StockRequest> {
        if self.stock.status != StockStatus::AwaitingLinks
            || self.is_removed()
            || self.held_by_scale_removal()
        {
            return None;
        }
        self.send_to_stock(links)
    }

    #[cfg(test)]
    pub fn skip_awaiting_links(&mut self) {
        if self.stock.status == StockStatus::AwaitingLinks && !self.is_removed() {
            self.stock.status = StockStatus::Skipped;
            self.version += 1;
        }
    }

    pub fn ensure_not_held_by_scale_removal(&self) -> Result<(), DomainError> {
        if self.held_by_scale_removal() {
            return Err(rule("ticket_removed_at_scale", REMOVED_AT_SCALE));
        }
        Ok(())
    }

    pub fn ensure_repostable(&self) -> Result<(), DomainError> {
        self.ensure_not_held_by_scale_removal()?;
        if self.waits_for_approval() {
            return Err(rule(
                "manual_ticket_awaiting_approval",
                "Este ticket manual só entra no estoque depois que um responsável aprovar.",
            ));
        }
        if self.is_refused_in_approval() {
            return Err(rule(
                "manual_ticket_refused",
                "Um responsável recusou este ticket manual. Corrija o ticket para pedir a aprovação \
                 de novo.",
            ));
        }
        match self.stock.status {
            StockStatus::Rejected | StockStatus::Reverted => Ok(()),
            _ => Err(rule(
                "ticket_not_repostable",
                "Só um ticket recusado pelo estoque ou com o lançamento desfeito pode ser relançado.",
            )),
        }
    }

    pub fn repost(
        &mut self,
        harvest_id: Option<Uuid>,
        links: &TicketLinks,
    ) -> Result<Option<StockRequest>, DomainError> {
        self.ensure_repostable()?;
        self.stock.harvest_id = harvest_id;
        self.stock.repost_due = false;
        Ok(self.send_to_stock(links))
    }

    /// Leaves the ticket "Sem safra", or gives the choice back to the stock. `false` when the
    /// ticket already is as asked.
    pub fn choose_without_harvest(&mut self, without_harvest: bool) -> Result<bool, DomainError> {
        self.ensure_not_held_by_scale_removal()?;
        if self.stock.status.in_stock() {
            return Err(rule("ticket_in_stock", IN_STOCK_HARVEST));
        }
        if self.stock.without_harvest() == without_harvest {
            return Ok(false);
        }
        self.stock.without_harvest = without_harvest;
        self.stock.harvest_id = None;
        Ok(true)
    }

    /// The person chose a harvest, or left it to the stock, in the repost itself.
    pub fn forget_without_harvest(&mut self) {
        self.stock.without_harvest = false;
    }

    /// What tells two tickets of the same load apart from others (#150): the
    /// direction, the tractor plate and the Brasília day of the second weighing.
    pub fn load_key(&self) -> Option<String> {
        let plate = self.tractor_plate()?;
        let day = self
            .second_weighing_at
            .with_timezone(&Sao_Paulo)
            .date_naive();
        Some(format!(
            "{}:{}:{day}",
            self.direction.as_str(),
            plate.as_str()
        ))
    }

    /// A person saw the possible duplicate and posts it anyway: it isn't
    /// compared again until its load key changes.
    pub fn post_anyway(&mut self) {
        self.stock.posted_anyway_for = self.load_key();
    }

    pub fn waits_as_possible_duplicate(&self) -> bool {
        self.stock.status == StockStatus::Rejected
            && self.stock.rejection.as_deref() == Some(POSSIBLE_DUPLICATE)
    }

    /// The refusal that keeps a manual ticket out of the stock while nobody approved it.
    fn approval_missing(&self) -> Option<&'static str> {
        match self.manual()?.approval {
            ManualApproval::Waiting => Some(AWAITING_APPROVAL),
            ManualApproval::Refused(..) => Some(APPROVAL_REFUSED),
            ManualApproval::NotRequired | ManualApproval::Approved(_) => None,
        }
    }

    fn is_rejected_with(&self, code: &str) -> bool {
        self.stock.status == StockStatus::Rejected && self.stock.rejection.as_deref() == Some(code)
    }

    pub fn waits_for_approval(&self) -> bool {
        self.is_rejected_with(AWAITING_APPROVAL)
    }

    pub fn is_refused_in_approval(&self) -> bool {
        self.is_rejected_with(APPROVAL_REFUSED)
    }

    /// Approves a manual ticket that waits, or one refused before, and sends it to the stock.
    pub fn approve_manual(
        &mut self,
        user_id: Uuid,
        at: DateTime<Utc>,
        links: &TicketLinks,
    ) -> Result<Option<StockRequest>, DomainError> {
        if !self.waits_for_approval() && !self.is_refused_in_approval() {
            return Err(not_awaiting_approval());
        }
        self.decide_manual(ManualApproval::Approved(ManualDecision {
            at: moment(at),
            user_id,
        }));
        Ok(self.send_to_stock(links))
    }

    pub fn refuse_manual(
        &mut self,
        user_id: Uuid,
        reason: Reason,
        at: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        if !self.waits_for_approval() {
            return Err(not_awaiting_approval());
        }
        self.decide_manual(ManualApproval::Refused(
            ManualDecision {
                at: moment(at),
                user_id,
            },
            reason.as_str().to_string(),
        ));
        self.stock.rejection = Some(APPROVAL_REFUSED.to_string());
        Ok(())
    }

    fn decide_manual(&mut self, approval: ManualApproval) {
        if let TicketOrigin::Manual(manual) = &mut self.origin {
            manual.approval = approval;
        }
    }

    /// Who approved saw other data: a change in what reaches the stock ends an approval, and any
    /// correction puts a refused ticket back to wait. A ticket typed before the rule was approved
    /// by nobody, so with the rule on (`approval_active`) the change asks for the first approval.
    pub fn end_approval(&mut self, moves: bool, approval_active: bool) -> bool {
        let ends = match self.manual().map(|manual| &manual.approval) {
            Some(ManualApproval::NotRequired) => moves && approval_active,
            Some(ManualApproval::Approved(_)) => moves,
            Some(ManualApproval::Refused(..)) => true,
            Some(ManualApproval::Waiting) | None => false,
        };
        if ends {
            self.decide_manual(ManualApproval::Waiting);
        }
        ends
    }

    /// `end_approval` for a change made without a repost: a refused ticket waits at once, any
    /// other when it is relaunched.
    pub fn ask_approval_again(&mut self, moves: bool, approval_active: bool) {
        if self.end_approval(moves, approval_active) && self.stock.status == StockStatus::Rejected {
            self.stock.rejection = Some(AWAITING_APPROVAL.to_string());
            self.stock.weight_grams = None;
        }
    }

    /// Which tickets can be marked "Não lançar" (#150 AC-2): one that an exit can
    /// cover, out of the stock.
    pub fn ensure_markable(&self, links: &TicketLinks) -> Result<(), DomainError> {
        if self.stock.status.in_stock() {
            return Err(rule("ticket_in_stock", IN_STOCK_MARK));
        }
        self.ensure_coverable(links)
    }

    /// Which tickets an exit typed by hand can cover, in the stock or not.
    pub fn ensure_coverable(&self, links: &TicketLinks) -> Result<(), DomainError> {
        if self.stock.do_not_post.is_some() {
            return Err(rule(
                "ticket_not_markable",
                "Este ticket já está marcado “Não lançar”.",
            ));
        }
        if self.manual().is_some()
            || self.direction != Direction::Outbound
            || self.third_party
            || self.stock.status == StockStatus::Skipped
            || links.product_id.is_none()
            || !links.producer.own_stock()
        {
            return Err(rule(
                "ticket_not_markable",
                "Só um ticket de saída da balança, do estoque próprio e com o produto vinculado, pode ser marcado “Não lançar”.",
            ));
        }
        Ok(())
    }

    /// The load left in the exit `mark` names, so this ticket never goes to the
    /// stock. `ensure_markable` comes first.
    pub fn mark_do_not_post(&mut self, mark: DoNotPost) {
        self.stock.status = StockStatus::Skipped;
        self.stock.rejection = None;
        self.stock.repost_due = false;
        self.stock.do_not_post = Some(mark);
    }

    /// Ends the mark. The ticket waits as one not checked yet, so one deleted at
    /// the scale goes nowhere until it returns.
    pub fn release_do_not_post(&mut self) -> Option<DoNotPost> {
        let mark = self.stock.do_not_post.take()?;
        self.stock.status = StockStatus::AwaitingLinks;
        Some(mark)
    }

    /// Undoes the mark and sends the ticket through the normal check at once.
    pub fn undo_do_not_post(
        &mut self,
        links: &TicketLinks,
    ) -> Result<Option<StockRequest>, DomainError> {
        if self.release_do_not_post().is_none() {
            return Err(rule(
                "ticket_not_marked",
                "Este ticket não está marcado “Não lançar”.",
            ));
        }
        Ok(self.request_stock(links))
    }

    /// How much more (or less, below zero) the ticket weighs than what the exit
    /// that covers it still had.
    pub fn covered_difference_grams(&self) -> Option<i64> {
        let covered = self.stock.do_not_post.as_ref()?.covered_quantity_grams?;
        Some(self.final_weight_grams() - covered)
    }

    #[cfg(test)]
    pub fn mark_for_test(&mut self) {
        self.mark_do_not_post(DoNotPost {
            at: DateTime::UNIX_EPOCH,
            user_id: Uuid::nil(),
            reason: "Venda digitada".to_string(),
            covered_by: crate::enterprise::value_objects::do_not_post::CoveringExitKind::Movement,
            covered_by_id: Uuid::nil(),
            covered_quantity_grams: Some(17_000_000),
        });
    }

    #[cfg(test)]
    pub fn drop_repost_due(&mut self) {
        self.stock.repost_due = false;
    }

    #[cfg(test)]
    pub fn mark_repost_due(&mut self) {
        self.stock.repost_due = true;
    }

    /// Whether it waits for its month to be reopened in the financeiro, and is not removed.
    pub fn awaits_open_month(&self) -> bool {
        !self.is_removed()
            && self.stock.status == StockStatus::Rejected
            && self.stock.rejection.as_deref() == Some("period_closed")
    }

    /// Whether the rollout of ADR 0013 still owes this ticket its one repost:
    /// flagged, still refused for lack of balance, and not removed.
    pub fn awaits_rollout_repost(&self) -> bool {
        self.stock.repost_due
            && !self.is_removed()
            && self.stock.status == StockStatus::Rejected
            && self.stock.rejection.as_deref() == Some("insufficient_stock")
    }

    pub fn revert(&mut self) -> Result<Uuid, DomainError> {
        let not_posted = || {
            rule(
                "ticket_not_posted",
                "Só um ticket lançado no estoque pode ter o lançamento desfeito.",
            )
        };
        if self.stock.status != StockStatus::Posted {
            return Err(not_posted());
        }
        let movement_id = self.stock.movement_id.ok_or_else(not_posted)?;
        self.stock.status = StockStatus::ReversalRequested;
        Ok(movement_id)
    }

    pub fn record_posted(
        &mut self,
        movement_id: Uuid,
        negative_balance: Option<NegativeBalance>,
    ) -> bool {
        self.record_posted_in(movement_id, negative_balance, None)
    }

    pub fn record_posted_in(
        &mut self,
        movement_id: Uuid,
        negative_balance: Option<NegativeBalance>,
        harvest: Option<Option<Uuid>>,
    ) -> bool {
        if self.stock.status != StockStatus::Requested {
            return false;
        }
        self.stock.status = StockStatus::Posted;
        self.stock.movement_id = Some(movement_id);
        self.stock.negative_balance = negative_balance;
        self.stock.posted_harvest = harvest;
        self.stock.residue = None;
        self.stock.ever_posted = Some(true);
        true
    }

    pub fn record_residue(&mut self, answer: Option<ResidueAnswer>) {
        self.stock.residue = answer;
    }

    pub fn record_rejected(&mut self, code: &str) -> bool {
        if self.stock.status != StockStatus::Requested {
            return false;
        }
        self.stock.status = StockStatus::Rejected;
        self.stock.rejection = Some(code.to_string());
        true
    }

    pub fn record_reversed(&mut self) -> bool {
        if self.stock.status != StockStatus::ReversalRequested {
            return false;
        }
        self.stock.status = StockStatus::Reverted;
        self.stock.movement_id = None;
        self.stock.negative_balance = None;
        self.stock.ever_posted = Some(true);
        true
    }

    pub fn record_reversal_rejected(&mut self, code: &str, title_id: Option<Uuid>) -> bool {
        if self.stock.status != StockStatus::ReversalRequested {
            return false;
        }
        self.stock.status = StockStatus::Posted;
        self.stock.rejection = Some(code.to_string());
        self.stock.rejection_title_id = title_id;
        true
    }

    pub fn remove(&mut self, reason: Reason, user_id: Option<Uuid>) -> Result<(), DomainError> {
        if self.stock.status.in_stock() {
            return Err(rule("ticket_in_stock", IN_STOCK_REMOVAL));
        }
        self.stock.do_not_post = None;
        if self.deleted_at.is_none() {
            self.deleted_at = Some(moment(Utc::now()));
            self.removal_reason = Some(reason.as_str().to_string());
            self.removed_by_user_id = user_id;
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn remove_for_test(&mut self) {
        self.remove(Reason::of_mark("Ticket duplicado").unwrap(), None)
            .unwrap();
    }

    pub fn correct(
        &mut self,
        user_id: Uuid,
        reason: Reason,
        changes: TicketChanges,
    ) -> Result<bool, DomainError> {
        if self.held_by_scale_removal() {
            return Err(rule("ticket_removed_at_scale", REMOVED_AT_SCALE));
        }
        self.amend(
            Amendment::User(user_id, reason.as_str()),
            changes,
            IN_STOCK_CORRECTION,
        )?
        .ok_or_else(|| {
            rule(
                "ticket_unchanged",
                "A correção não altera nenhum campo do ticket.",
            )
        })
    }

    pub fn correct_manual(
        &mut self,
        user_id: Uuid,
        reason: Reason,
        changes: TicketChanges,
        source_document: Option<Option<SourceDocument>>,
        approval_active: bool,
    ) -> Result<bool, DomainError> {
        if self.held_by_scale_removal() {
            return Err(rule("ticket_removed_at_scale", REMOVED_AT_SCALE));
        }
        let mut edited = self.edit(changes)?;
        if let (Some(document), TicketOrigin::Manual(manual)) =
            (source_document, &mut edited.next.origin)
            && manual.source_document != document
        {
            let text = |document: &Option<SourceDocument>| {
                FieldValue::Text(
                    document
                        .as_ref()
                        .map_or_else(String::new, |document| document.text().to_string()),
                )
            };
            edited.changes.push(FieldChange::new(
                "source_document",
                text(&manual.source_document),
                text(&document),
            ));
            manual.source_document = document;
        }
        let moves = self
            .apply_edit(
                Amendment::User(user_id, reason.as_str()),
                edited,
                IN_STOCK_CORRECTION,
            )?
            .ok_or_else(|| {
                rule(
                    "ticket_unchanged",
                    "A correção não altera nenhum campo do ticket.",
                )
            })?;
        self.ask_approval_again(moves, approval_active);
        Ok(moves)
    }

    #[cfg(test)]
    pub fn resend(
        &mut self,
        fingerprint: &str,
        changes: TicketChanges,
    ) -> Result<Option<bool>, DomainError> {
        self.resend_at(fingerprint, changes, Utc::now())
    }

    /// A version that moves the stock waits for a person when the ticket was ever posted or
    /// corrected by hand, when another change is waiting, or when it marks or unmarks "pesagem
    /// avulsa". While an accepted change is being reversed every version waits.
    pub fn resend_at(
        &mut self,
        fingerprint: &str,
        changes: TicketChanges,
        at: DateTime<Utc>,
    ) -> Result<Option<bool>, DomainError> {
        let edited = self.edit(changes)?;
        let kept_plate = edited.changes.iter().any(|change| {
            matches!(change.field.as_str(), "tractor_plate" | "trailer_plates")
                && self.keeps_plate(&change.field)
        });
        let reverting = self
            .pending_scale_change()
            .is_some_and(|change| change.status() == ScaleChangeStatus::Reverting);
        if kept_plate
            || reverting
            || edited.moves
                && (self.was_ever_posted()
                    || self.corrected_by_hand()
                    || self.pending_scale_change().is_some()
                    || edited.next.third_party != self.third_party)
        {
            return Err(rule("ticket_in_stock", IN_STOCK_RESEND));
        }
        let moves = self.apply_edit(Amendment::Scale, edited, IN_STOCK_RESEND)?;
        if moves.is_some() {
            self.last_sent_fingerprint = Some(fingerprint.to_string());
            self.close_scale_change_by_import(fingerprint, at);
        }
        Ok(moves)
    }

    pub fn mark_last_sent(&mut self, fingerprint: &str) -> bool {
        if self.was_last_sent_as(fingerprint) {
            return false;
        }
        self.last_sent_fingerprint = Some(fingerprint.to_string());
        true
    }

    fn edit(&self, changes: TicketChanges) -> Result<Edited, DomainError> {
        let mut next = self.clone();
        let mut edits: Vec<FieldChange> = Vec::new();
        let mut moves = false;
        let mut changed = |field: &str, before: FieldValue, after: FieldValue, stock: bool| {
            edits.push(FieldChange::new(field, before, after));
            moves |= stock;
        };

        if let Some(scale_code) = changes.scale_code {
            let scale_code = SCALE_CODE.required(&scale_code)?;
            if scale_code != next.scale_code {
                let before = std::mem::replace(&mut next.scale_code, scale_code.clone());
                changed(
                    "scale_code",
                    FieldValue::Text(before),
                    FieldValue::Text(scale_code),
                    false,
                );
            }
        }
        if let Some(direction) = changes.direction
            && direction != next.direction
        {
            let before = std::mem::replace(&mut next.direction, direction);
            changed(
                "direction",
                FieldValue::Direction(before),
                FieldValue::Direction(direction),
                true,
            );
        }
        if let Some(tare_weight_kg) = changes.tare_weight_kg
            && tare_weight_kg != next.tare_weight_kg
        {
            let before = std::mem::replace(&mut next.tare_weight_kg, tare_weight_kg);
            changed(
                "tare_weight_kg",
                FieldValue::Kilograms(before),
                FieldValue::Kilograms(tare_weight_kg),
                true,
            );
        }
        if let Some(gross_weight_kg) = changes.gross_weight_kg
            && gross_weight_kg != next.gross_weight_kg
        {
            let before = std::mem::replace(&mut next.gross_weight_kg, gross_weight_kg);
            next.warns_heavy_weight = true;
            changed(
                "gross_weight_kg",
                FieldValue::Kilograms(before),
                FieldValue::Kilograms(gross_weight_kg),
                true,
            );
        }
        if let Some(first_weighing_at) = changes.first_weighing_at.map(moment)
            && first_weighing_at != next.first_weighing_at
        {
            let before = std::mem::replace(&mut next.first_weighing_at, first_weighing_at);
            changed(
                "first_weighing_at",
                FieldValue::Moment(before),
                FieldValue::Moment(first_weighing_at),
                false,
            );
        }
        if let Some(second_weighing_at) = changes.second_weighing_at.map(moment)
            && second_weighing_at != next.second_weighing_at
        {
            let before = std::mem::replace(&mut next.second_weighing_at, second_weighing_at);
            changed(
                "second_weighing_at",
                FieldValue::Moment(before),
                FieldValue::Moment(second_weighing_at),
                true,
            );
        }
        if let Some(tractor_plate) = changes.tractor_plate
            && tractor_plate != next.tractor_plate
        {
            let before = std::mem::replace(&mut next.tractor_plate, tractor_plate.clone());
            changed(
                "tractor_plate",
                FieldValue::Plate(before),
                FieldValue::Plate(tractor_plate),
                false,
            );
        }
        if let Some(trailer_plates) = changes.trailer_plates
            && trailer_plates != next.trailer_plates
        {
            let before = std::mem::replace(&mut next.trailer_plates, trailer_plates.clone());
            changed(
                "trailer_plates",
                FieldValue::Plates(before),
                FieldValue::Plates(trailer_plates),
                false,
            );
        }
        if let Some(product) = changes.product
            && product != next.product
        {
            let stock = product.as_ref().map(TicketProduct::alias_id)
                != next.product.as_ref().map(TicketProduct::alias_id);
            let before = std::mem::replace(&mut next.product, product.clone());
            changed(
                "product",
                FieldValue::Product(before),
                FieldValue::Product(product),
                stock,
            );
        }
        let mut participant_changes = changes.participants;
        participant_changes.sort_by_key(|change| rank(change.partner_type));
        for change in participant_changes {
            let current = next.participant(change.partner_type).cloned();
            if current.as_ref() == change.participant.as_ref() {
                continue;
            }
            let stock = moves_stock(change.partner_type)
                && current.as_ref().map(Participant::alias_id)
                    != change.participant.as_ref().map(Participant::alias_id);
            next.participants
                .retain(|participant| participant.partner_type != change.partner_type);
            next.participants.extend(change.participant.clone());
            changed(
                &participant_field(change.partner_type),
                FieldValue::Participant(current),
                FieldValue::Participant(change.participant),
                stock,
            );
        }
        if let Some(discounts) = changes.discounts
            && discounts != next.discounts
        {
            let stock = discount_weights(&discounts) != discount_weights(&next.discounts);
            let before = std::mem::replace(&mut next.discounts, discounts.clone());
            if stock {
                next.single_discount_approval = None;
            }
            changed(
                "discounts",
                FieldValue::Discounts(before),
                FieldValue::Discounts(discounts),
                stock,
            );
        }
        if let Some(third_party) = changes.third_party
            && third_party != next.third_party
        {
            let before = std::mem::replace(&mut next.third_party, third_party);
            changed(
                "third_party",
                FieldValue::Flag(before),
                FieldValue::Flag(third_party),
                true,
            );
        }
        next.participants = sorted(next.participants);
        Ok(Edited {
            next,
            changes: edits,
            moves,
        })
    }

    fn amend(
        &mut self,
        amendment: Amendment<'_>,
        changes: TicketChanges,
        in_stock: &str,
    ) -> Result<Option<bool>, DomainError> {
        let edited = self.edit(changes)?;
        self.apply_edit(amendment, edited, in_stock)
    }

    fn apply_edit(
        &mut self,
        amendment: Amendment<'_>,
        edited: Edited,
        in_stock: &str,
    ) -> Result<Option<bool>, DomainError> {
        let Edited {
            mut next,
            changes,
            moves,
        } = edited;
        if changes.is_empty() {
            return Ok(None);
        }
        if moves && self.stock.status.in_stock() {
            return Err(rule("ticket_in_stock", in_stock));
        }
        check_body(
            next.tare_weight_kg,
            next.gross_weight_kg,
            next.first_weighing_at,
            next.second_weighing_at,
            &next.participants,
            &next.discounts,
        )?;
        let (user_id, source, reason) = match amendment {
            Amendment::User(user_id, reason) => (Some(user_id), CorrectionSource::User, reason),
            Amendment::Scale => {
                let source = source_of_resend(&changes);
                let reason = match source {
                    CorrectionSource::ScaleTransport => SCALE_TRANSPORT_REASON,
                    _ => SCALE_RESEND_REASON,
                };
                (None, source, reason)
            }
            Amendment::Fixed(source) => (None, source, SCALE_RESEND_REASON),
        };
        let now = moment(Utc::now());
        let corrected_at = match self.corrections.last() {
            Some(last) if last.corrected_at >= now => last.corrected_at + Duration::microseconds(1),
            _ => now,
        };
        next.corrections.push(TicketCorrection {
            corrected_at,
            user_id,
            reason: reason.to_string(),
            fields: changes.iter().map(|change| change.field.clone()).collect(),
            source,
            changes: Some(changes),
            scale_change_id: None,
        });
        *self = next;
        Ok(Some(moves))
    }

    pub fn restock(&mut self, links: &TicketLinks) -> Option<StockRequest> {
        if self.third_party {
            self.stock.status = StockStatus::Skipped;
            self.stock.rejection = None;
            return None;
        }
        let out_of_stock = matches!(
            self.stock.status,
            StockStatus::Skipped | StockStatus::AwaitingLinks
        ) || self.waits_as_possible_duplicate();
        if out_of_stock && !self.held_by_scale_removal() {
            return self.send_to_stock(links);
        }
        None
    }

    #[cfg(test)]
    pub fn mark_alerted(&mut self, at: DateTime<Utc>) {
        self.stock.alerted_at = Some(at);
    }

    #[cfg(test)]
    pub fn sent_before_the_final_weight(&mut self) {
        self.stock.weight_grams = None;
    }

    #[cfg(test)]
    pub fn age_removals_for_test(&mut self, by: Duration) {
        self.scale_removals = self
            .scale_removals
            .iter()
            .map(|removal| removal.created_earlier_for_test(by))
            .collect();
    }

    #[cfg(test)]
    pub fn push_scale_removal_for_test(&mut self, removal: ScaleRemoval) {
        self.scale_removals.push(removal);
    }

    #[cfg(test)]
    pub fn replace_scale_removal_for_test(&mut self, removal: ScaleRemoval) {
        if let Some(stored) = self
            .scale_removals
            .iter_mut()
            .find(|stored| stored.id() == removal.id())
        {
            *stored = removal;
        }
    }

    #[cfg(test)]
    pub fn with_next_version(&self) -> Self {
        Self {
            version: self.version + 1,
            ..self.clone()
        }
    }

    #[cfg(test)]
    pub fn arrived_at(self, created_at: DateTime<Utc>) -> Self {
        Self { created_at, ..self }
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use shared_kernel::events::ResidueSkipped;

    use super::*;

    #[test]
    fn a_manual_ticket_is_numbered_m_n_never_third_party_and_keeps_its_manual_data() {
        use crate::enterprise::value_objects::manual_ticket::ManualReason;

        let manual = ManualTicketData {
            number: 12,
            reason: ManualReason::PaperTicket,
            source_document: None,
            created_by_user_id: Uuid::now_v7(),
            via_assistant: false,
            approval: ManualApproval::NotRequired,
        };
        let ticket = Ticket::new_manual(
            Uuid::now_v7(),
            TicketDraft {
                third_party: true,
                ..draft()
            },
            manual.clone(),
        )
        .unwrap();

        assert_eq!(ticket.scale_code(), "M-12");
        assert_eq!(ticket.external_id(), "M-12");
        assert!(!ticket.third_party());
        assert_eq!(ticket.origin().as_str(), "manual");
        assert_eq!(ticket.manual(), Some(&manual));
        assert_eq!(Ticket::new(draft()).unwrap().origin(), &TicketOrigin::Scale);
    }

    fn manual_ticket(approval: ManualApproval) -> Ticket {
        Ticket::new_manual(
            Uuid::now_v7(),
            draft(),
            ManualTicketData {
                number: 1,
                reason: crate::enterprise::value_objects::manual_ticket::ManualReason::PaperTicket,
                source_document: None,
                created_by_user_id: Uuid::now_v7(),
                via_assistant: false,
                approval,
            },
        )
        .unwrap()
    }

    fn approval(ticket: &Ticket) -> &ManualApproval {
        &ticket.manual().unwrap().approval
    }

    fn reweigh(ticket: &mut Ticket, approval_active: bool) {
        ticket
            .correct_manual(
                Uuid::now_v7(),
                reason(),
                TicketChanges {
                    gross_weight_kg: Some(34_000),
                    ..Default::default()
                },
                None,
                approval_active,
            )
            .unwrap();
    }

    fn reword(ticket: &mut Ticket) {
        let document = SourceDocument::restore("000123".to_string(), "000123".to_string());
        ticket
            .correct_manual(
                Uuid::now_v7(),
                reason(),
                TicketChanges::default(),
                Some(Some(document)),
                true,
            )
            .unwrap();
    }

    #[test]
    fn a_waiting_manual_ticket_never_asks_for_the_stock_until_it_is_approved() {
        let mut ticket = manual_ticket(ManualApproval::Waiting);

        assert_eq!(ticket.admit(&linked()), None);
        assert!(ticket.waits_for_approval());
        assert_eq!(ticket.stock().weight_grams(), None);
        assert_eq!(ticket.request_stock(&linked()), None);
        assert_eq!(ticket.restock(&linked()), None);
        assert!(matches!(
            ticket.repost(None, &linked()),
            Err(DomainError::Rule {
                code: "manual_ticket_awaiting_approval",
                ..
            })
        ));

        let approver = Uuid::now_v7();
        let request = ticket
            .approve_manual(approver, Utc::now(), &linked())
            .unwrap()
            .unwrap();
        assert_eq!(request.quantity_grams, ticket.final_weight_grams());
        assert_eq!(ticket.stock().status(), StockStatus::Requested);
        assert_eq!(ticket.stock().rejection(), None);
        assert_eq!(approval(&ticket).decision().unwrap().user_id, approver);
        assert!(matches!(
            ticket.approve_manual(approver, Utc::now(), &linked()),
            Err(DomainError::Rule {
                code: "manual_ticket_not_waiting",
                ..
            })
        ));
    }

    #[test]
    fn while_the_rule_is_off_a_ticket_typed_before_it_never_waits() {
        let mut ticket = manual_ticket(ManualApproval::NotRequired);

        assert!(ticket.admit(&linked()).is_some());
        ticket.record_rejected("insufficient_stock");
        reweigh(&mut ticket, false);
        assert_eq!(approval(&ticket), &ManualApproval::NotRequired);
        assert!(ticket.repost(None, &linked()).unwrap().is_some());
    }

    #[test]
    fn with_the_rule_on_a_ticket_typed_before_it_waits_only_when_what_reaches_the_stock_changed() {
        let mut ticket = manual_ticket(ManualApproval::NotRequired);
        assert!(ticket.admit(&linked()).is_some());
        ticket.record_posted(Uuid::now_v7(), None);
        ticket.revert().unwrap();
        ticket.record_reversed();

        reword(&mut ticket);
        assert_eq!(approval(&ticket), &ManualApproval::NotRequired);
        assert!(ticket.clone().repost(None, &linked()).unwrap().is_some());

        reweigh(&mut ticket, true);
        assert_eq!(approval(&ticket), &ManualApproval::Waiting);
        assert_eq!(ticket.stock().status(), StockStatus::Reverted);
        assert_eq!(ticket.repost(None, &linked()).unwrap(), None);
        assert!(ticket.waits_for_approval());
    }

    #[test]
    fn a_refused_ticket_waits_again_after_any_correction_and_can_still_be_approved() {
        let mut ticket = manual_ticket(ManualApproval::Waiting);
        ticket.admit(&linked());
        ticket
            .refuse_manual(Uuid::now_v7(), reason(), Utc::now())
            .unwrap();
        assert!(ticket.is_refused_in_approval());
        assert_eq!(
            approval(&ticket).refusal_reason(),
            Some("Placa digitada errada")
        );
        assert!(
            ticket
                .refuse_manual(Uuid::now_v7(), reason(), Utc::now())
                .is_err()
        );
        assert!(matches!(
            ticket.repost(None, &linked()),
            Err(DomainError::Rule {
                code: "manual_ticket_refused",
                ..
            })
        ));
        assert!(
            ticket
                .clone()
                .approve_manual(Uuid::now_v7(), Utc::now(), &linked())
                .unwrap()
                .is_some()
        );

        reword(&mut ticket);
        assert!(ticket.waits_for_approval());
        assert_eq!(approval(&ticket), &ManualApproval::Waiting);
    }

    #[test]
    fn only_a_correction_that_moves_the_stock_ends_an_approval() {
        let mut ticket = manual_ticket(ManualApproval::Waiting);
        ticket.admit(&linked());
        ticket
            .approve_manual(Uuid::now_v7(), Utc::now(), &linked())
            .unwrap();
        ticket.record_posted(Uuid::now_v7(), None);
        reword(&mut ticket);
        assert_eq!(approval(&ticket).as_str(), "approved");

        ticket.revert().unwrap();
        ticket.record_reversed();
        let mut untouched = ticket.clone();
        assert!(untouched.repost(None, &linked()).unwrap().is_some());

        reweigh(&mut ticket, true);
        assert_eq!(ticket.stock().status(), StockStatus::Reverted);
        assert_eq!(approval(&ticket), &ManualApproval::Waiting);
        assert_eq!(ticket.repost(None, &linked()).unwrap(), None);
        assert!(ticket.waits_for_approval());
    }

    fn product() -> TicketProduct {
        TicketProduct::new(Some("SOJA"), Uuid::now_v7()).unwrap()
    }

    fn producer() -> Participant {
        Participant::new(PartnerType::Producer, Some("Magno"), Uuid::now_v7()).unwrap()
    }

    fn weight(kg: &str) -> DiscountWeight {
        DiscountWeight::from_kg(Decimal::from_str(kg).unwrap(), "discounts.0.weight_kg").unwrap()
    }

    fn discount(kg: &str) -> Discount {
        Discount::new(Some("Umidade"), Uuid::now_v7(), None, None, weight(kg)).unwrap()
    }

    fn draft() -> TicketDraft {
        TicketDraft {
            company_id: Uuid::now_v7(),
            scale_id: Uuid::now_v7(),
            external_id: "9001".to_string(),
            scale_code: "48213".to_string(),
            direction: Direction::Inbound,
            tare_weight_kg: 15_000,
            gross_weight_kg: 33_000,
            first_weighing_at: "2026-10-13T14:20:00-03:00".parse().unwrap(),
            second_weighing_at: "2026-10-13T14:55:00-03:00".parse().unwrap(),
            tractor_plate: Some(Plate::parse("tractor_plate", "ABC1D23").unwrap().unwrap()),
            trailer_plates: Vec::new(),
            product: Some(product()),
            participants: vec![
                Participant::new(PartnerType::Driver, Some("José"), Uuid::now_v7()).unwrap(),
                producer(),
            ],
            discounts: vec![
                Discount::new(
                    Some("Umidade"),
                    Uuid::now_v7(),
                    Some(Decimal::from_str("18").unwrap()),
                    Some(Decimal::from_str("3").unwrap()),
                    weight("540"),
                )
                .unwrap(),
            ],
            third_party: false,
            sent_fingerprint: "f".repeat(64),
        }
    }

    fn linked() -> TicketLinks {
        TicketLinks {
            product_id: Some(Uuid::now_v7()),
            producer: ParticipantLink::Partner(Uuid::now_v7()),
            customer_id: Some(Uuid::now_v7()),
            no_stock: false,
            impurity_grams: None,
        }
    }

    fn reason() -> Reason {
        Reason::new("Placa digitada errada").unwrap()
    }

    fn ticket_in(status: StockStatus) -> Ticket {
        let mut ticket = Ticket::new(draft()).unwrap();
        ticket.stock = TicketStock::restore(
            status,
            status.holds_movement().then(Uuid::now_v7),
            (status == StockStatus::Rejected).then(|| "insufficient_stock".to_string()),
            None,
            None,
            None,
        )
        .unwrap();
        ticket
    }

    #[test]
    fn a_ticket_marked_do_not_post_is_never_sent_to_the_stock() {
        let marked = || {
            let mut ticket = ticket_in(StockStatus::Rejected);
            ticket.mark_for_test();
            ticket
        };
        let mut unmarked = ticket_in(StockStatus::Skipped);
        assert!(unmarked.restock(&linked()).is_some());

        for send in [
            |ticket: &mut Ticket| ticket.restock(&linked()),
            |ticket: &mut Ticket| ticket.admit(&linked()),
            |ticket: &mut Ticket| ticket.request_stock(&linked()),
            |ticket: &mut Ticket| ticket.repost_scale_change(&linked()).unwrap(),
        ] {
            let mut ticket = marked();
            assert_eq!(send(&mut ticket), None);
            assert_eq!(ticket, marked_as(&ticket));
        }
        assert!(matches!(
            marked().repost(None, &linked()),
            Err(DomainError::Rule {
                code: "ticket_not_repostable",
                ..
            })
        ));
        assert!(!marked().awaits_rollout_repost());
    }

    fn own_stock() -> TicketLinks {
        TicketLinks {
            producer: ParticipantLink::OwnStock,
            ..linked()
        }
    }

    fn exit_in(status: StockStatus) -> Ticket {
        let mut ticket = ticket_in(status);
        ticket.direction = Direction::Outbound;
        ticket
    }

    #[test]
    fn only_an_own_stock_exit_of_the_scale_out_of_the_stock_is_markable() {
        for status in [
            StockStatus::AwaitingLinks,
            StockStatus::Rejected,
            StockStatus::Reverted,
        ] {
            assert!(exit_in(status).ensure_markable(&own_stock()).is_ok());
        }
        for status in [
            StockStatus::Requested,
            StockStatus::Posted,
            StockStatus::ReversalRequested,
        ] {
            assert!(matches!(
                exit_in(status).ensure_markable(&own_stock()),
                Err(DomainError::Rule {
                    code: "ticket_in_stock",
                    ..
                })
            ));
            assert!(exit_in(status).ensure_coverable(&own_stock()).is_ok());
        }
        let mut third_party = exit_in(StockStatus::Rejected);
        third_party.third_party = true;
        let mut marked = exit_in(StockStatus::Rejected);
        marked.mark_for_test();
        let refused = [
            (ticket_in(StockStatus::Rejected), own_stock()),
            (third_party, own_stock()),
            (marked, own_stock()),
            (exit_in(StockStatus::Skipped), own_stock()),
            (exit_in(StockStatus::Rejected), linked()),
            (
                exit_in(StockStatus::Rejected),
                TicketLinks {
                    product_id: None,
                    ..own_stock()
                },
            ),
        ];
        for (ticket, links) in refused {
            assert!(matches!(
                ticket.ensure_markable(&links),
                Err(DomainError::Rule {
                    code: "ticket_not_markable",
                    ..
                })
            ));
        }
    }

    #[test]
    fn undoing_the_mark_clears_it_and_checks_the_ticket_again() {
        let mut ticket = exit_in(StockStatus::Rejected);
        assert!(matches!(
            ticket.undo_do_not_post(&own_stock()),
            Err(DomainError::Rule {
                code: "ticket_not_marked",
                ..
            })
        ));
        ticket.mark_for_test();
        assert_eq!(ticket.covered_difference_grams(), Some(460_000));

        assert!(ticket.undo_do_not_post(&own_stock()).unwrap().is_some());

        assert_eq!(ticket.stock().status(), StockStatus::Requested);
        assert_eq!(ticket.stock().mark(), None);
        assert_eq!(ticket.covered_difference_grams(), None);
    }

    #[test]
    fn removing_a_marked_ticket_ends_the_mark() {
        let mut ticket = exit_in(StockStatus::Rejected);
        ticket.mark_for_test();

        ticket.remove_for_test();

        assert_eq!(ticket.stock().mark(), None);
        assert_eq!(ticket.stock().status(), StockStatus::Skipped);
    }

    #[test]
    fn the_load_key_is_the_direction_the_plate_and_the_brasilia_day() {
        let ticket = Ticket::new(TicketDraft {
            direction: Direction::Outbound,
            tractor_plate: Some(Plate::parse("tractor_plate", "ABC1D23").unwrap().unwrap()),
            first_weighing_at: "2026-10-14T01:00:00Z".parse().unwrap(),
            second_weighing_at: "2026-10-14T02:30:00Z".parse().unwrap(),
            ..draft()
        })
        .unwrap();
        let without_plate = Ticket::new(TicketDraft {
            tractor_plate: None,
            ..draft()
        })
        .unwrap();

        assert_eq!(
            ticket.load_key().as_deref(),
            Some("outbound:ABC1D23:2026-10-13")
        );
        assert_eq!(without_plate.load_key(), None);
    }

    #[test]
    fn only_a_refusal_as_possible_duplicate_is_checked_again_by_a_correction() {
        let mut waiting = Ticket::new(draft()).unwrap();
        waiting.admit(&linked()).unwrap();
        assert!(waiting.record_rejected(POSSIBLE_DUPLICATE));
        let mut refused = ticket_in(StockStatus::Rejected);

        assert!(waiting.restock(&linked()).is_some());
        assert_eq!(waiting.stock().status(), StockStatus::Requested);
        assert_eq!(refused.restock(&linked()), None);
        assert_eq!(refused.stock().status(), StockStatus::Rejected);
    }

    fn marked_as(ticket: &Ticket) -> Ticket {
        let mut expected = ticket.clone();
        expected.mark_for_test();
        expected
    }

    #[test]
    fn computes_the_net_and_final_weights_and_orders_participants_by_role() {
        let ticket = Ticket::new(draft()).unwrap();

        assert_eq!(ticket.net_weight_kg(), 18_000);
        assert_eq!(ticket.discount_weight_kg().to_string(), "540");
        assert_eq!(ticket.final_weight_kg().to_string(), "17460");
        assert_eq!(ticket.final_weight_grams(), 17_460_000);
        assert_eq!(
            ticket.participants()[0].partner_type(),
            PartnerType::Producer
        );
    }

    #[test]
    fn a_ticket_with_the_links_goes_to_the_stock_with_its_final_weight_in_grams() {
        let mut ticket = Ticket::new(draft()).unwrap();
        let links = linked();

        let request = ticket.admit(&links).unwrap();

        assert_eq!(ticket.stock().status(), StockStatus::Requested);
        assert_eq!(request.kind, TicketStockKind::Entry);
        assert_eq!(request.quantity_grams, 17_460_000);
        assert_eq!(ticket.stock().weight_grams(), Some(17_460_000));
        assert_eq!(request.owner_id, links.producer.partner_id());
        assert_eq!(request.counterparty_id, None);
        assert_eq!(request.occurred_at, ticket.second_weighing_at());
    }

    #[test]
    fn an_outbound_ticket_names_its_customer_as_counterparty_and_the_own_stock_has_no_owner() {
        let mut ticket = Ticket::new(TicketDraft {
            direction: Direction::Outbound,
            ..draft()
        })
        .unwrap();
        let links = TicketLinks {
            producer: ParticipantLink::OwnStock,
            ..linked()
        };

        let request = ticket.admit(&links).unwrap();

        assert_eq!(request.kind, TicketStockKind::Exit);
        assert_eq!(request.owner_id, None);
        assert_eq!(request.counterparty_id, links.customer_id);
    }

    #[test]
    fn a_third_party_ticket_without_product_or_net_weight_is_skipped() {
        let drafts = [
            TicketDraft {
                third_party: true,
                ..draft()
            },
            TicketDraft {
                product: None,
                ..draft()
            },
            TicketDraft {
                gross_weight_kg: 15_000,
                discounts: Vec::new(),
                ..draft()
            },
        ];

        for draft in drafts {
            let mut ticket = Ticket::new(draft).unwrap();
            assert!(ticket.admit(&linked()).is_none());
            assert_eq!(ticket.stock().status(), StockStatus::Skipped);
        }
    }

    #[test]
    fn missing_links_or_a_missing_producer_wait_for_links() {
        let mut unlinked = Ticket::new(draft()).unwrap();
        let mut without_producer = Ticket::new(TicketDraft {
            participants: Vec::new(),
            ..draft()
        })
        .unwrap();

        assert!(
            unlinked
                .admit(&TicketLinks {
                    product_id: None,
                    ..linked()
                })
                .is_none()
        );
        assert!(without_producer.admit(&linked()).is_none());
        assert_eq!(unlinked.stock().status(), StockStatus::AwaitingLinks);
        assert_eq!(
            without_producer.stock().status(),
            StockStatus::AwaitingLinks
        );
    }

    #[test]
    fn the_job_only_requests_tickets_awaiting_links() {
        let mut awaiting = ticket_in(StockStatus::AwaitingLinks);
        let mut rejected = ticket_in(StockStatus::Rejected);

        assert!(awaiting.request_stock(&linked()).is_some());
        assert!(rejected.request_stock(&linked()).is_none());
        assert_eq!(rejected.stock().status(), StockStatus::Rejected);
    }

    #[test]
    fn answers_change_the_ticket_only_in_the_status_that_waits_for_them() {
        let movement_id = Uuid::now_v7();
        let mut requested = ticket_in(StockStatus::Requested);

        assert!(!requested.record_reversed());
        assert!(requested.record_posted(movement_id, None));
        assert_eq!(requested.stock().movement_id(), Some(movement_id));
        assert!(!requested.record_rejected("insufficient_stock"));
        assert_eq!(requested.stock().status(), StockStatus::Posted);

        let mut refused = ticket_in(StockStatus::Requested);
        assert!(refused.record_rejected("invalid"));
        assert_eq!(refused.stock().rejection(), Some("invalid"));
    }

    #[test]
    fn the_residue_goes_with_the_load_and_leaves_with_its_reversal() {
        let residue = TicketResidue::new(Uuid::now_v7(), Uuid::now_v7(), 600_000).unwrap();
        let mut ticket = ticket_in(StockStatus::Requested);
        ticket.record_posted(Uuid::now_v7(), None);
        ticket.record_residue(Some(ResidueAnswer::Recorded(residue)));
        assert_eq!(ticket.stock().residue(), Some(residue));

        ticket.revert().unwrap();
        assert_eq!(
            ticket.stock().residue_movement_id(),
            Some(residue.movement_id())
        );
        let mut refused = ticket.clone();
        refused.record_reversal_rejected("invalid", None);
        assert_eq!(refused.stock().residue(), Some(residue));

        ticket.record_reversed();
        assert_eq!(ticket.stock().residue_answer(), None);
        let request = ticket
            .repost(
                None,
                &TicketLinks {
                    impurity_grams: Some(500_000),
                    ..linked()
                },
            )
            .unwrap()
            .unwrap();
        assert_eq!(request.impurity_grams, Some(500_000));
        ticket.record_posted(Uuid::now_v7(), None);
        assert_eq!(ticket.stock().residue_answer(), None);
    }

    #[test]
    fn why_there_was_no_residue_stays_until_the_ticket_is_sent_again() {
        let skipped = ResidueAnswer::Skipped(ResidueSkipped::NoResidueProduct);
        let mut ticket = ticket_in(StockStatus::Requested);
        ticket.record_posted(Uuid::now_v7(), None);
        ticket.record_residue(Some(skipped));
        ticket.revert().unwrap();
        ticket.record_reversed();
        assert_eq!(ticket.stock().residue_answer(), Some(skipped));
        assert_eq!(ticket.stock().residue_movement_id(), None);

        ticket.repost(None, &linked()).unwrap();
        assert_eq!(ticket.stock().residue_answer(), None);
    }

    #[test]
    fn a_reversal_ends_reverted_without_movement_or_back_in_the_stock_with_the_code() {
        let mut reverted = ticket_in(StockStatus::Posted);
        let movement_id = reverted.stock().movement_id().unwrap();
        assert_eq!(reverted.revert().unwrap(), movement_id);
        assert!(reverted.record_reversed());
        assert_eq!(reverted.stock().status(), StockStatus::Reverted);
        assert_eq!(reverted.stock().movement_id(), None);

        let mut refused = ticket_in(StockStatus::Posted);
        refused.revert().unwrap();
        assert!(refused.record_reversal_rejected("movement_not_found", None));
        assert_eq!(refused.stock().status(), StockStatus::Posted);
        assert!(refused.stock().movement_id().is_some());
        assert_eq!(refused.stock().rejection(), Some("movement_not_found"));
    }

    #[test]
    fn only_a_posted_ticket_is_reverted() {
        assert!(matches!(
            ticket_in(StockStatus::Reverted).revert(),
            Err(DomainError::Rule {
                code: "ticket_not_posted",
                ..
            })
        ));
    }

    #[test]
    fn a_repost_clears_the_rejection_and_takes_the_harvest() {
        let mut ticket = ticket_in(StockStatus::Rejected);
        let harvest_id = Uuid::now_v7();

        let request = ticket.repost(Some(harvest_id), &linked()).unwrap().unwrap();

        assert_eq!(request.harvest_id, Some(harvest_id));
        assert_eq!(ticket.stock().rejection(), None);
        assert_eq!(ticket.stock().harvest_id(), Some(harvest_id));
        assert!(matches!(
            ticket_in(StockStatus::Posted).repost(None, &linked()),
            Err(DomainError::Rule {
                code: "ticket_not_repostable",
                ..
            })
        ));
    }

    #[test]
    fn sem_safra_is_chosen_only_out_of_the_stock_and_a_harvest_chosen_later_wins() {
        for status in [
            StockStatus::Requested,
            StockStatus::Posted,
            StockStatus::ReversalRequested,
        ] {
            assert!(matches!(
                ticket_in(status).choose_without_harvest(true),
                Err(DomainError::Rule {
                    code: "ticket_in_stock",
                    ..
                })
            ));
        }
        for status in [
            StockStatus::Skipped,
            StockStatus::AwaitingLinks,
            StockStatus::Rejected,
            StockStatus::Reverted,
        ] {
            let mut ticket = ticket_in(status);
            ticket.stock.harvest_id = Some(Uuid::now_v7());
            assert!(ticket.choose_without_harvest(true).unwrap());
            assert!(ticket.stock().without_harvest());
            assert_eq!(ticket.stock().harvest_id(), None);
            assert_eq!(ticket.stock().status(), status);
            assert!(!ticket.choose_without_harvest(true).unwrap());
            assert!(ticket.choose_without_harvest(false).unwrap());
            assert!(!ticket.stock().without_harvest());
            assert!(!ticket.choose_without_harvest(false).unwrap());
        }
        let mut ticket = ticket_in(StockStatus::Rejected);
        ticket.choose_without_harvest(true).unwrap();
        ticket.repost(None, &linked()).unwrap();
        assert!(ticket.stock().without_harvest());
        ticket.record_rejected("insufficient_stock");
        ticket.repost(Some(Uuid::now_v7()), &linked()).unwrap();
        assert!(!ticket.stock().without_harvest());
    }

    #[test]
    fn a_ticket_in_the_stock_is_not_removed() {
        for status in [
            StockStatus::Requested,
            StockStatus::Posted,
            StockStatus::ReversalRequested,
        ] {
            assert!(matches!(
                ticket_in(status).remove(Reason::of_mark("Ticket duplicado").unwrap(), None),
                Err(DomainError::Rule {
                    code: "ticket_in_stock",
                    ..
                })
            ));
        }
        let mut reverted = ticket_in(StockStatus::Reverted);
        reverted.remove_for_test();
        assert!(reverted.is_removed());
    }

    #[test]
    fn a_correction_records_who_why_and_the_fields_it_changed() {
        let mut ticket = ticket_in(StockStatus::Posted);
        let user_id = Uuid::now_v7();

        let moves = ticket
            .correct(
                user_id,
                reason(),
                TicketChanges {
                    tractor_plate: Some(Some(
                        Plate::parse("tractor_plate", "XYZ9A87").unwrap().unwrap(),
                    )),
                    scale_code: Some("48213".to_string()),
                    ..TicketChanges::default()
                },
            )
            .unwrap();

        assert!(!moves);
        assert_eq!(ticket.stock().status(), StockStatus::Posted);
        let correction = &ticket.corrections()[0];
        assert_eq!(correction.user_id(), Some(user_id));
        assert_eq!(correction.reason(), "Placa digitada errada");
        assert_eq!(correction.fields(), ["tractor_plate"]);
        assert!(ticket.is_corrected());
    }

    #[test]
    fn a_field_that_moves_the_stock_is_refused_while_the_ticket_is_in_the_stock() {
        let mut ticket = ticket_in(StockStatus::Posted);

        match ticket.correct(
            Uuid::now_v7(),
            reason(),
            TicketChanges {
                gross_weight_kg: Some(34_000),
                ..TicketChanges::default()
            },
        ) {
            Err(DomainError::Rule { code, message }) => {
                assert_eq!(code, "ticket_in_stock");
                assert_eq!(
                    message,
                    "Desfaça o lançamento do ticket no estoque antes de corrigir este campo."
                );
            }
            other => panic!("expected ticket_in_stock, got {other:?}"),
        }
        assert!(!ticket.is_corrected());
        assert_eq!(ticket.gross_weight_kg(), 33_000);
    }

    #[test]
    fn a_resend_that_changes_the_ticket_is_a_correction_without_a_user() {
        let mut ticket = ticket_in(StockStatus::Posted);

        let moves = ticket
            .resend(
                "e".repeat(64).as_str(),
                TicketChanges {
                    scale_code: Some("48214".to_string()),
                    gross_weight_kg: Some(33_000),
                    ..TicketChanges::default()
                },
            )
            .unwrap();

        assert_eq!(moves, Some(false));
        let correction = &ticket.corrections()[0];
        assert_eq!(correction.user_id(), None);
        assert_eq!(correction.reason(), "Corrigido pela balança");
        assert_eq!(correction.fields(), ["scale_code"]);
        assert!(ticket.was_sent_as(&"e".repeat(64)));
        assert!(ticket.was_sent_as(&"f".repeat(64)));
    }

    #[test]
    fn a_resend_that_only_renames_or_changes_the_percentage_does_not_move_the_stock() {
        let mut ticket = ticket_in(StockStatus::Posted);
        let producer = ticket.participant(PartnerType::Producer).unwrap().clone();
        let product = ticket.product().unwrap().clone();
        let discount = ticket.discounts()[0].clone();

        let moves = ticket
            .resend(
                "e",
                TicketChanges {
                    product: Some(Some(
                        TicketProduct::new(Some("Soja nova"), product.alias_id()).unwrap(),
                    )),
                    participants: vec![ParticipantChange {
                        partner_type: PartnerType::Producer,
                        participant: Some(
                            Participant::new(
                                PartnerType::Producer,
                                Some("Magno Renomeado"),
                                producer.alias_id(),
                            )
                            .unwrap(),
                        ),
                    }],
                    discounts: Some(vec![
                        Discount::new(
                            Some("Umidade (%)"),
                            discount.alias_id(),
                            Some(Decimal::from_str("19").unwrap()),
                            Some(Decimal::from_str("4").unwrap()),
                            weight("540"),
                        )
                        .unwrap(),
                    ]),
                    ..TicketChanges::default()
                },
            )
            .unwrap();

        assert_eq!(moves, Some(false));
        assert_eq!(
            ticket.corrections()[0].fields(),
            ["product", "participants.producer", "discounts"]
        );
        assert_eq!(ticket.stock().status(), StockStatus::Posted);
    }

    #[test]
    fn a_resend_that_moves_the_stock_is_refused_while_the_ticket_is_in_the_stock() {
        let mut ticket = ticket_in(StockStatus::Posted);
        let before = ticket.clone();

        match ticket.resend(
            "e",
            TicketChanges {
                gross_weight_kg: Some(34_000),
                ..TicketChanges::default()
            },
        ) {
            Err(DomainError::Rule { code, message }) => {
                assert_eq!(code, "ticket_in_stock");
                assert_eq!(
                    message,
                    "Desfaça o lançamento do ticket no estoque antes de reenviá-lo."
                );
            }
            other => panic!("expected ticket_in_stock, got {other:?}"),
        }
        assert_eq!(ticket, before);
    }

    #[test]
    fn another_alias_or_discount_weight_under_the_same_names_moves_the_stock() {
        type ChangeOf = fn(&Ticket) -> TicketChanges;
        let changes: Vec<(&str, ChangeOf)> = vec![
            ("product alias", |ticket| TicketChanges {
                product: Some(Some(
                    TicketProduct::new(ticket.product().unwrap().name(), Uuid::now_v7()).unwrap(),
                )),
                ..TicketChanges::default()
            }),
            ("producer alias", |ticket| TicketChanges {
                participants: vec![ParticipantChange {
                    partner_type: PartnerType::Producer,
                    participant: Some(
                        Participant::new(
                            PartnerType::Producer,
                            ticket.participant(PartnerType::Producer).unwrap().name(),
                            Uuid::now_v7(),
                        )
                        .unwrap(),
                    ),
                }],
                ..TicketChanges::default()
            }),
            ("discount weight", |ticket| {
                let current = &ticket.discounts()[0];
                TicketChanges {
                    discounts: Some(vec![
                        Discount::new(
                            current.name(),
                            current.alias_id(),
                            current.measured_value(),
                            current.discount_percentage(),
                            weight("540.001"),
                        )
                        .unwrap(),
                    ]),
                    ..TicketChanges::default()
                }
            }),
            ("discount alias", |ticket| {
                let current = &ticket.discounts()[0];
                TicketChanges {
                    discounts: Some(vec![
                        Discount::new(
                            current.name(),
                            Uuid::now_v7(),
                            current.measured_value(),
                            current.discount_percentage(),
                            weight("540"),
                        )
                        .unwrap(),
                    ]),
                    ..TicketChanges::default()
                }
            }),
        ];

        for (field, change) in changes {
            let mut ticket = ticket_in(StockStatus::Posted);
            let before = ticket.clone();
            let resent = ticket.resend("e", change(&before));
            assert!(
                matches!(
                    resent,
                    Err(DomainError::Rule {
                        code: "ticket_in_stock",
                        ..
                    })
                ),
                "{field} resent: {resent:?}"
            );
            let corrected = ticket.correct(Uuid::now_v7(), reason(), change(&before));
            assert!(
                matches!(
                    corrected,
                    Err(DomainError::Rule {
                        code: "ticket_in_stock",
                        ..
                    })
                ),
                "{field} corrected: {corrected:?}"
            );
            assert_eq!(ticket, before, "{field}");

            let mut ticket = ticket_in(StockStatus::Reverted);
            let change = change(&ticket);
            assert!(
                ticket.correct(Uuid::now_v7(), reason(), change).unwrap(),
                "{field}"
            );
        }
    }

    #[test]
    fn a_correction_that_only_renames_or_changes_the_analysis_does_not_move_a_requested_ticket() {
        let mut ticket = ticket_in(StockStatus::Requested);
        let stock = ticket.stock().clone();
        let product = ticket.product().unwrap().clone();
        let discount = ticket.discounts()[0].clone();

        let moves = ticket
            .correct(
                Uuid::now_v7(),
                reason(),
                TicketChanges {
                    product: Some(Some(
                        TicketProduct::new(Some("Soja nova"), product.alias_id()).unwrap(),
                    )),
                    discounts: Some(vec![
                        Discount::new(
                            discount.name(),
                            discount.alias_id(),
                            Some(Decimal::from_str("17").unwrap()),
                            Some(Decimal::from_str("2").unwrap()),
                            weight("540"),
                        )
                        .unwrap(),
                    ]),
                    ..TicketChanges::default()
                },
            )
            .unwrap();

        assert!(!moves);
        assert_eq!(ticket.corrections()[0].fields(), ["product", "discounts"]);
        assert_eq!(ticket.stock(), &stock);
    }

    #[test]
    fn a_resend_that_changes_no_field_leaves_the_ticket_as_it_is() {
        let mut ticket = Ticket::new(draft()).unwrap();
        let before = ticket.clone();

        let moves = ticket
            .resend(
                "e",
                TicketChanges {
                    gross_weight_kg: Some(33_000),
                    ..TicketChanges::default()
                },
            )
            .unwrap();

        assert_eq!(moves, None);
        assert_eq!(ticket, before);
    }

    #[test]
    fn a_request_that_changes_nothing_is_refused() {
        let mut ticket = Ticket::new(draft()).unwrap();
        let same_producer = ticket.participant(PartnerType::Producer).cloned();

        assert!(matches!(
            ticket.correct(
                Uuid::now_v7(),
                reason(),
                TicketChanges {
                    gross_weight_kg: Some(33_000),
                    participants: vec![ParticipantChange {
                        partner_type: PartnerType::Producer,
                        participant: same_producer,
                    }],
                    ..TicketChanges::default()
                },
            ),
            Err(DomainError::Rule {
                code: "ticket_unchanged",
                ..
            })
        ));
    }

    #[test]
    fn a_correction_keeps_every_invariant_of_the_register() {
        let cases = [
            (
                TicketChanges {
                    gross_weight_kg: Some(14_000),
                    ..TicketChanges::default()
                },
                "gross_weight_kg",
            ),
            (
                TicketChanges {
                    second_weighing_at: Some("2026-10-13T14:00:00-03:00".parse().unwrap()),
                    ..TicketChanges::default()
                },
                "second_weighing_at",
            ),
            (
                TicketChanges {
                    gross_weight_kg: Some(15_100),
                    ..TicketChanges::default()
                },
                "discounts",
            ),
        ];

        for (changes, field) in cases {
            let mut ticket = ticket_in(StockStatus::Reverted);
            match ticket.correct(Uuid::now_v7(), reason(), changes) {
                Err(DomainError::Invalid { field: actual, .. }) => assert_eq!(actual, field),
                other => panic!("expected invalid {field}, got {other:?}"),
            }
            assert!(!ticket.is_corrected());
        }
    }

    #[test]
    fn a_reverted_ticket_keeps_its_status_after_a_weight_correction() {
        let mut ticket = ticket_in(StockStatus::Reverted);

        let moves = ticket
            .correct(
                Uuid::now_v7(),
                reason(),
                TicketChanges {
                    gross_weight_kg: Some(34_000),
                    ..TicketChanges::default()
                },
            )
            .unwrap();

        assert!(moves);
        assert!(ticket.restock(&linked()).is_none());
        assert_eq!(ticket.stock().status(), StockStatus::Reverted);
        assert_eq!(
            ticket
                .repost(None, &linked())
                .unwrap()
                .unwrap()
                .quantity_grams,
            18_460_000
        );
    }

    #[test]
    fn marking_third_party_skips_the_ticket_and_clears_the_rejection() {
        let mut ticket = ticket_in(StockStatus::Rejected);

        ticket
            .correct(
                Uuid::now_v7(),
                reason(),
                TicketChanges {
                    third_party: Some(true),
                    ..TicketChanges::default()
                },
            )
            .unwrap();

        assert!(ticket.restock(&linked()).is_none());
        assert_eq!(ticket.stock().status(), StockStatus::Skipped);
        assert_eq!(ticket.stock().rejection(), None);
        assert_eq!(ticket.corrections()[0].fields(), ["third_party"]);
    }

    #[test]
    fn a_ticket_counts_as_posted_once_it_was_and_an_unrecorded_row_once_it_was_sent() {
        let rejected = |weight_grams, ever_posted| {
            TicketStock::restore(
                StockStatus::Rejected,
                None,
                Some("insufficient_stock".to_string()),
                None,
                weight_grams,
                None,
            )
            .unwrap()
            .with_ever_posted(ever_posted)
            .was_ever_posted()
        };
        assert!(rejected(Some(1_000), None));
        assert!(!rejected(None, None));
        assert!(!rejected(Some(1_000), Some(false)));
        assert!(rejected(None, Some(true)));

        let mut ticket = Ticket::new(draft()).unwrap();
        ticket.admit(&linked()).unwrap();
        assert!(!ticket.was_ever_posted());
        ticket.record_posted(Uuid::now_v7(), None);
        ticket.revert().unwrap();
        ticket.record_reversed();
        ticket.repost(None, &linked()).unwrap().unwrap();
        ticket.record_rejected("insufficient_stock");
        assert!(ticket.was_ever_posted());
    }

    #[test]
    fn a_reversed_ticket_counts_as_posted_whatever_its_row_recorded_and_keeps_it() {
        for recorded in [None, Some(false)] {
            let mut ticket = Ticket::new(draft()).unwrap();
            ticket.stock =
                TicketStock::restore(StockStatus::Reverted, None, None, None, None, None)
                    .unwrap()
                    .with_ever_posted(recorded);
            ticket.third_party = true;

            ticket.restock(&linked());

            assert_eq!(ticket.stock().status(), StockStatus::Skipped);
            assert!(ticket.was_ever_posted(), "{recorded:?}");
        }
    }

    #[test]
    fn unmarking_third_party_sends_the_ticket_through_the_check_of_a_new_one() {
        let mut ticket = Ticket::new(TicketDraft {
            third_party: true,
            ..draft()
        })
        .unwrap();
        ticket.admit(&linked());

        ticket
            .correct(
                Uuid::now_v7(),
                reason(),
                TicketChanges {
                    third_party: Some(false),
                    ..TicketChanges::default()
                },
            )
            .unwrap();

        assert!(ticket.restock(&linked()).is_some());
        assert_eq!(ticket.stock().status(), StockStatus::Requested);
    }

    #[test]
    fn changing_a_participant_names_its_role_and_only_producer_and_customer_move_the_stock() {
        let mut ticket = ticket_in(StockStatus::Posted);
        let carrier = Participant::new(
            PartnerType::Carrier,
            Some("Transportes Alfa"),
            Uuid::now_v7(),
        )
        .unwrap();

        let moves = ticket
            .correct(
                Uuid::now_v7(),
                reason(),
                TicketChanges {
                    participants: vec![ParticipantChange {
                        partner_type: PartnerType::Carrier,
                        participant: Some(carrier),
                    }],
                    ..TicketChanges::default()
                },
            )
            .unwrap();

        assert!(!moves);
        assert_eq!(ticket.corrections()[0].fields(), ["participants.carrier"]);
        assert!(
            ticket
                .clone()
                .correct(
                    Uuid::now_v7(),
                    reason(),
                    TicketChanges {
                        participants: vec![ParticipantChange {
                            partner_type: PartnerType::Producer,
                            participant: None,
                        }],
                        ..TicketChanges::default()
                    },
                )
                .is_err()
        );
    }

    #[test]
    fn corrections_stay_in_order_even_when_made_in_the_same_microsecond() {
        let mut ticket = Ticket::new(draft()).unwrap();
        for code in ["1", "2", "3"] {
            ticket
                .correct(
                    Uuid::now_v7(),
                    reason(),
                    TicketChanges {
                        scale_code: Some(code.to_string()),
                        ..TicketChanges::default()
                    },
                )
                .unwrap();
        }

        let times: Vec<_> = ticket
            .corrections()
            .iter()
            .map(TicketCorrection::corrected_at)
            .collect();
        assert!(times.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn the_stock_state_ties_the_movement_and_the_rejection_to_the_status() {
        assert!(TicketStock::restore(StockStatus::Posted, None, None, None, None, None).is_err());
        assert!(
            TicketStock::restore(
                StockStatus::Requested,
                Some(Uuid::now_v7()),
                None,
                None,
                None,
                None
            )
            .is_err()
        );
        assert!(TicketStock::restore(StockStatus::Rejected, None, None, None, None, None).is_err());
        assert!(
            TicketStock::restore(
                StockStatus::AwaitingLinks,
                None,
                Some("insufficient_stock".to_string()),
                None,
                None,
                None
            )
            .is_err()
        );
        assert!(
            TicketStock::restore(
                StockStatus::Posted,
                Some(Uuid::now_v7()),
                Some("insufficient_stock".to_string()),
                None,
                None,
                None
            )
            .is_ok()
        );
    }

    #[test]
    fn a_stock_weight_is_absent_for_a_ticket_sent_before_and_positive_otherwise() {
        let posted = |weight_grams| {
            TicketStock::restore(
                StockStatus::Posted,
                Some(Uuid::now_v7()),
                None,
                None,
                weight_grams,
                None,
            )
        };

        assert_eq!(posted(None).unwrap().weight_kg(), None);
        assert_eq!(
            posted(Some(33_442_500))
                .unwrap()
                .weight_kg()
                .map(|kg| kg.to_string()),
            Some("33442.5".to_string())
        );
        assert!(posted(Some(0)).is_err());
        assert!(posted(Some(-1)).is_err());
    }

    fn ticket_250_draft() -> TicketDraft {
        TicketDraft {
            tare_weight_kg: 15_000,
            gross_weight_kg: 49_300,
            discounts: vec![discount("857.5")],
            ..draft()
        }
    }

    fn ticket_250() -> Ticket {
        Ticket::new(ticket_250_draft()).unwrap()
    }

    #[test]
    fn the_stock_takes_the_final_weight_exact_to_the_gram() {
        let mut ticket = ticket_250();

        let request = ticket.admit(&linked()).unwrap();

        assert_eq!(ticket.net_weight_kg(), 34_300);
        assert_eq!(ticket.discount_weight_grams(), 857_500);
        assert_eq!(ticket.discount_weight_kg().to_string(), "857.5");
        assert_eq!(ticket.final_weight_grams(), 33_442_500);
        assert_eq!(ticket.final_weight_kg().to_string(), "33442.5");
        assert_eq!(request.quantity_grams, 33_442_500);
        assert_eq!(ticket.stock().weight_grams(), Some(33_442_500));
    }

    #[test]
    fn an_exit_without_discounts_takes_its_net_weight() {
        let mut ticket = Ticket::new(TicketDraft {
            direction: Direction::Outbound,
            tare_weight_kg: 15_000,
            gross_weight_kg: 45_000,
            discounts: Vec::new(),
            ..draft()
        })
        .unwrap();

        let request = ticket.admit(&linked()).unwrap();

        assert_eq!(request.kind, TicketStockKind::Exit);
        assert_eq!(request.quantity_grams, 30_000_000);
        assert_eq!(ticket.stock().weight_grams(), Some(30_000_000));
    }

    #[test]
    fn discounts_equal_to_the_net_weight_leave_a_final_weight_of_zero_out_of_the_stock() {
        let mut ticket = Ticket::new(TicketDraft {
            tare_weight_kg: 15_000,
            gross_weight_kg: 15_001,
            discounts: vec![discount("0.5"), discount("0.500")],
            ..draft()
        })
        .unwrap();

        assert!(ticket.admit(&linked()).is_none());

        assert_eq!(ticket.final_weight_grams(), 0);
        assert_eq!(ticket.stock().status(), StockStatus::Skipped);
        assert_eq!(ticket.stock().weight_grams(), None);
    }

    #[test]
    fn discounts_may_not_pass_the_net_weight_by_a_single_gram() {
        let above = Ticket::new(TicketDraft {
            tare_weight_kg: 15_000,
            gross_weight_kg: 15_001,
            discounts: vec![discount("1.001")],
            ..draft()
        });

        assert!(matches!(
            above,
            Err(DomainError::Invalid {
                field: "discounts",
                ..
            })
        ));
    }

    #[test]
    fn a_third_party_weighing_with_discounts_never_goes_to_the_stock() {
        let mut ticket = Ticket::new(TicketDraft {
            third_party: true,
            ..ticket_250_draft()
        })
        .unwrap();

        assert!(ticket.admit(&linked()).is_none());

        assert_eq!(ticket.stock().status(), StockStatus::Skipped);
        assert_eq!(ticket.stock().weight_grams(), None);
    }

    #[test]
    fn a_ticket_sent_before_at_its_net_weight_takes_its_final_weight_when_reposted() {
        let mut ticket = ticket_250();
        ticket.stock = TicketStock::restore(
            StockStatus::Posted,
            Some(Uuid::now_v7()),
            None,
            None,
            None,
            None,
        )
        .unwrap();

        ticket.revert().unwrap();
        assert!(ticket.record_reversed());
        assert_eq!(ticket.stock().weight_grams(), None);
        let request = ticket.repost(None, &linked()).unwrap().unwrap();

        assert_eq!(request.quantity_grams, 33_442_500);
        assert_eq!(ticket.stock().weight_grams(), Some(33_442_500));
    }

    #[test]
    fn an_exit_with_discounts_takes_its_final_weight_as_the_rule_holds_in_both_directions() {
        let mut ticket = Ticket::new(TicketDraft {
            direction: Direction::Outbound,
            ..ticket_250_draft()
        })
        .unwrap();

        let request = ticket.admit(&linked()).unwrap();

        assert_eq!(request.kind, TicketStockKind::Exit);
        assert_eq!(request.quantity_grams, 33_442_500);
        assert_eq!(ticket.stock().weight_grams(), Some(33_442_500));
    }

    #[test]
    fn a_ticket_keeps_the_weight_it_sent_through_a_posting_and_its_reversal() {
        let mut ticket = ticket_250();
        ticket.admit(&linked()).unwrap();

        assert!(ticket.record_posted(Uuid::now_v7(), None));
        assert_eq!(ticket.stock().weight_grams(), Some(33_442_500));
        ticket.revert().unwrap();
        assert!(ticket.record_reversed());

        assert_eq!(ticket.stock().status(), StockStatus::Reverted);
        assert_eq!(ticket.stock().weight_grams(), Some(33_442_500));
        assert_eq!(
            ticket.stock().weight_kg().map(|kg| kg.to_string()),
            Some("33442.5".to_string())
        );
    }

    #[test]
    fn a_ticket_not_yet_sent_has_no_stock_weight_while_it_waits_for_links() {
        let mut ticket = ticket_250();

        assert!(ticket.admit(&TicketLinks::default()).is_none());

        assert_eq!(ticket.stock().status(), StockStatus::AwaitingLinks);
        assert_eq!(ticket.stock().weight_grams(), None);
        assert_eq!(ticket.final_weight_grams(), 33_442_500);
    }

    #[test]
    fn a_correction_of_the_discounts_with_grams_is_reposted_at_the_new_final_weight() {
        let mut ticket = ticket_in(StockStatus::Reverted);

        let moves = ticket
            .correct(
                Uuid::now_v7(),
                reason(),
                TicketChanges {
                    discounts: Some(vec![discount("728.875")]),
                    ..TicketChanges::default()
                },
            )
            .unwrap();

        assert!(moves);
        assert_eq!(ticket.corrections()[0].fields(), ["discounts"]);
        assert_eq!(
            ticket
                .repost(None, &linked())
                .unwrap()
                .unwrap()
                .quantity_grams,
            17_271_125
        );
    }

    #[test]
    fn a_ticket_out_of_the_stock_corrected_to_discounts_equal_to_its_net_weight_is_skipped() {
        for status in [StockStatus::AwaitingLinks, StockStatus::Skipped] {
            let mut ticket = ticket_in(status);

            let moves = ticket
                .correct(
                    Uuid::now_v7(),
                    reason(),
                    TicketChanges {
                        discounts: Some(vec![discount("18000")]),
                        ..TicketChanges::default()
                    },
                )
                .unwrap();

            assert!(moves, "{status:?}");
            assert!(ticket.restock(&linked()).is_none(), "{status:?}");
            assert_eq!(ticket.stock().status(), StockStatus::Skipped, "{status:?}");
        }
    }

    type Change = fn() -> TicketChanges;

    const EVERY_STATUS: [StockStatus; 7] = [
        StockStatus::Skipped,
        StockStatus::AwaitingLinks,
        StockStatus::Requested,
        StockStatus::Posted,
        StockStatus::Rejected,
        StockStatus::ReversalRequested,
        StockStatus::Reverted,
    ];

    fn in_the_stock(status: StockStatus) -> bool {
        matches!(
            status,
            StockStatus::Requested | StockStatus::Posted | StockStatus::ReversalRequested
        )
    }

    fn carrier() -> Participant {
        Participant::new(
            PartnerType::Carrier,
            Some("Transportes Alfa"),
            Uuid::now_v7(),
        )
        .unwrap()
    }

    /// Whether the scale would write the field just corrected without asking a person.
    fn enters_without_asking(ticket: &Ticket) -> bool {
        match ticket.corrections()[0].changes().unwrap() {
            [change] => change.enters_without_asking(),
            changes => panic!("one field each: {changes:?}"),
        }
    }

    #[test]
    fn a_correction_of_a_field_that_moves_the_stock_waits_for_a_ticket_out_of_the_stock() {
        let moving: Vec<(&str, Change)> = vec![
            ("direction", || TicketChanges {
                direction: Some(Direction::Outbound),
                ..TicketChanges::default()
            }),
            ("tare_weight_kg", || TicketChanges {
                tare_weight_kg: Some(15_100),
                ..TicketChanges::default()
            }),
            ("gross_weight_kg", || TicketChanges {
                gross_weight_kg: Some(34_000),
                ..TicketChanges::default()
            }),
            ("second_weighing_at", || TicketChanges {
                second_weighing_at: Some("2026-10-13T14:56:00-03:00".parse().unwrap()),
                ..TicketChanges::default()
            }),
            ("product", || TicketChanges {
                product: Some(None),
                ..TicketChanges::default()
            }),
            ("producer", || TicketChanges {
                participants: vec![ParticipantChange {
                    partner_type: PartnerType::Producer,
                    participant: Some(
                        Participant::new(PartnerType::Producer, Some("Outro"), Uuid::now_v7())
                            .unwrap(),
                    ),
                }],
                ..TicketChanges::default()
            }),
            ("customer", || TicketChanges {
                participants: vec![ParticipantChange {
                    partner_type: PartnerType::Customer,
                    participant: Some(
                        Participant::new(PartnerType::Customer, Some("Beta"), Uuid::now_v7())
                            .unwrap(),
                    ),
                }],
                ..TicketChanges::default()
            }),
            ("third_party", || TicketChanges {
                third_party: Some(true),
                ..TicketChanges::default()
            }),
            ("discounts", || TicketChanges {
                discounts: Some(Vec::new()),
                ..TicketChanges::default()
            }),
        ];
        let staying: Vec<(&str, Change)> = vec![
            ("scale_code", || TicketChanges {
                scale_code: Some("48299".to_string()),
                ..TicketChanges::default()
            }),
            ("first_weighing_at", || TicketChanges {
                first_weighing_at: Some("2026-10-13T14:10:00-03:00".parse().unwrap()),
                ..TicketChanges::default()
            }),
            ("tractor_plate", || TicketChanges {
                tractor_plate: Some(None),
                ..TicketChanges::default()
            }),
            ("trailer_plates", || TicketChanges {
                trailer_plates: Some(vec![
                    Plate::parse("trailer_plates", "DEF4G56").unwrap().unwrap(),
                ]),
                ..TicketChanges::default()
            }),
            ("carrier", || TicketChanges {
                participants: vec![ParticipantChange {
                    partner_type: PartnerType::Carrier,
                    participant: Some(carrier()),
                }],
                ..TicketChanges::default()
            }),
            ("driver", || TicketChanges {
                participants: vec![ParticipantChange {
                    partner_type: PartnerType::Driver,
                    participant: None,
                }],
                ..TicketChanges::default()
            }),
            ("grain merchant", || TicketChanges {
                participants: vec![ParticipantChange {
                    partner_type: PartnerType::GrainMerchant,
                    participant: Some(
                        Participant::new(PartnerType::GrainMerchant, Some("Gama"), Uuid::now_v7())
                            .unwrap(),
                    ),
                }],
                ..TicketChanges::default()
            }),
        ];

        for status in EVERY_STATUS {
            for (field, changes) in &moving {
                let mut ticket = ticket_in(status);
                let result = ticket.correct(Uuid::now_v7(), reason(), changes());
                if in_the_stock(status) {
                    assert!(
                        matches!(
                            result,
                            Err(DomainError::Rule {
                                code: "ticket_in_stock",
                                ..
                            })
                        ),
                        "{field} on {status:?}"
                    );
                    assert!(!ticket.is_corrected(), "{field} on {status:?}");
                } else {
                    assert!(result.unwrap(), "{field} on {status:?}");
                    assert_eq!(ticket.stock().status(), status, "{field} on {status:?}");
                    assert!(ticket.is_corrected(), "{field} on {status:?}");
                    assert!(!enters_without_asking(&ticket), "{field}");
                }
            }
            for (field, changes) in &staying {
                let mut ticket = ticket_in(status);
                let stock = ticket.stock().clone();
                let moves = ticket
                    .correct(Uuid::now_v7(), reason(), changes())
                    .unwrap_or_else(|error| panic!("{field} on {status:?}: {error:?}"));
                assert!(!moves, "{field} on {status:?}");
                assert_eq!(ticket.stock(), &stock, "{field} on {status:?}");
                assert!(enters_without_asking(&ticket), "{field}");
            }
        }
    }

    #[test]
    fn a_refused_correction_changes_nothing_in_the_ticket() {
        for status in [
            StockStatus::Requested,
            StockStatus::Posted,
            StockStatus::ReversalRequested,
        ] {
            let mut ticket = ticket_in(status);
            let before = ticket.clone();

            let result = ticket.correct(
                Uuid::now_v7(),
                reason(),
                TicketChanges {
                    scale_code: Some("48299".to_string()),
                    gross_weight_kg: Some(34_000),
                    ..TicketChanges::default()
                },
            );

            assert!(result.is_err(), "{status:?}");
            assert_eq!(ticket, before, "{status:?}");
        }
    }

    #[test]
    fn each_operation_is_allowed_only_in_the_statuses_that_make_sense() {
        for status in EVERY_STATUS {
            assert_eq!(
                ticket_in(status).revert().is_ok(),
                status == StockStatus::Posted,
                "revert on {status:?}"
            );
            assert_eq!(
                ticket_in(status).repost(None, &linked()).is_ok(),
                matches!(status, StockStatus::Rejected | StockStatus::Reverted),
                "repost on {status:?}"
            );
            assert_eq!(
                ticket_in(status)
                    .remove(Reason::of_mark("Ticket duplicado").unwrap(), None)
                    .is_ok(),
                !in_the_stock(status),
                "remove on {status:?}"
            );
            assert_eq!(
                ticket_in(status).request_stock(&linked()).is_some(),
                status == StockStatus::AwaitingLinks,
                "the job on {status:?}"
            );
        }
    }

    #[test]
    fn only_the_answer_a_status_waits_for_changes_the_ticket() {
        for status in EVERY_STATUS {
            for answer in 0..4 {
                let mut ticket = ticket_in(status);
                let before = ticket.clone();

                let applied = match answer {
                    0 => ticket.record_posted(Uuid::now_v7(), None),
                    1 => ticket.record_rejected("insufficient_stock"),
                    2 => ticket.record_reversed(),
                    _ => ticket.record_reversal_rejected("insufficient_stock", None),
                };

                let waited_for = matches!(
                    (status, answer),
                    (StockStatus::Requested, 0 | 1) | (StockStatus::ReversalRequested, 2 | 3)
                );
                assert_eq!(applied, waited_for, "{status:?} answer {answer}");
                if !waited_for {
                    assert_eq!(ticket, before, "{status:?} answer {answer}");
                }
            }
        }
    }

    #[test]
    fn a_ticket_never_waits_for_links_with_no_product_no_net_weight_or_as_third_party() {
        let drafts = [
            TicketDraft {
                third_party: true,
                ..draft()
            },
            TicketDraft {
                product: None,
                ..draft()
            },
            TicketDraft {
                gross_weight_kg: 15_000,
                discounts: Vec::new(),
                ..draft()
            },
        ];
        for draft in drafts {
            let mut unlinked = Ticket::new(draft).unwrap();

            assert!(unlinked.admit(&TicketLinks::default()).is_none());

            assert_eq!(unlinked.stock().status(), StockStatus::Skipped);
        }
    }

    #[test]
    fn a_repost_goes_wherever_the_ticket_stands_now() {
        let cases: [(TicketLinks, StockStatus); 2] = [
            (TicketLinks::default(), StockStatus::AwaitingLinks),
            (linked(), StockStatus::Requested),
        ];
        for status in [StockStatus::Rejected, StockStatus::Reverted] {
            for (links, expected) in &cases {
                let mut ticket = ticket_in(status);

                ticket.repost(None, links).unwrap();

                assert_eq!(ticket.stock().status(), *expected, "{status:?}");
                assert_eq!(ticket.stock().rejection(), None, "{status:?}");
            }
            let mut without_product = Ticket::new(TicketDraft {
                product: None,
                ..draft()
            })
            .unwrap();
            without_product.stock = ticket_in(status).stock;
            without_product.repost(None, &linked()).unwrap();
            assert_eq!(without_product.stock().status(), StockStatus::Skipped);
        }
    }

    #[test]
    fn marking_third_party_skips_every_status_out_of_the_stock_and_clears_the_refusal() {
        for status in [
            StockStatus::Skipped,
            StockStatus::AwaitingLinks,
            StockStatus::Rejected,
            StockStatus::Reverted,
        ] {
            let mut ticket = ticket_in(status);
            ticket
                .correct(
                    Uuid::now_v7(),
                    reason(),
                    TicketChanges {
                        third_party: Some(true),
                        ..TicketChanges::default()
                    },
                )
                .unwrap();

            assert!(ticket.restock(&linked()).is_none(), "{status:?}");

            assert_eq!(ticket.stock().status(), StockStatus::Skipped, "{status:?}");
            assert_eq!(ticket.stock().rejection(), None, "{status:?}");
            assert!(ticket.third_party(), "{status:?}");
        }
    }
}
