use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared_kernel::events::ResidueSkipped;
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, error_response};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, CallerKind, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::manual_ticket::ManualDiscountsBody;
use super::{WeighingState, present};
use crate::application::ports::harvest_catalog::MovedStock;
use crate::application::repositories::traits::ticket_repository::{
    HeldTicket, PossibleDuplicate, RedoView, ScaleReviewSummary, ScaleReviewTicketIds,
};
use crate::application::usecases::ticket::approve_single_discount::ApproveSingleDiscountRequest;
use crate::application::usecases::ticket::check_weight::CheckWeightRequest;
use crate::application::usecases::ticket::covering_exits::ListCoveringExitsRequest;
use crate::application::usecases::ticket::decide_scale_change::DecideScaleChangeRequest;
use crate::application::usecases::ticket::get::GetTicketRequest;
use crate::application::usecases::ticket::keep_scale_removal::KeepScaleRemovalRequest;
use crate::application::usecases::ticket::links::{ListTicketLinksRequest, ListTicketLinksUseCase};
use crate::application::usecases::ticket::list::ListTicketsRequest;
use crate::application::usecases::ticket::list_refused::ListRefusedTicketsRequest;
use crate::application::usecases::ticket::mark_do_not_post::MarkDoNotPostRequest;
use crate::application::usecases::ticket::purge::refuse_purge;
use crate::application::usecases::ticket::redo::RejectScaleRedoRequest;
use crate::application::usecases::ticket::register::{
    ImportedCodeRequest, ImportedDiscountRequest, ImportedParticipantRequest, RegisterTicketRequest,
};
use crate::application::usecases::ticket::remove::RemoveTicketRequest;
use crate::application::usecases::ticket::report_presence::{
    PresenceAnswer, ReportScalePresenceRequest,
};
use crate::application::usecases::ticket::repost::RepostTicketRequest;
use crate::application::usecases::ticket::revert::RevertTicketRequest;
use crate::application::usecases::ticket::revert_scale_removal::RevertScaleRemovalRequest;
use crate::application::usecases::ticket::scale_review_summary::ScaleReviewSummaryRequest;
use crate::application::usecases::ticket::set_scale_removal_reason::SetScaleRemovalReasonRequest;
use crate::application::usecases::ticket::undo_do_not_post::UndoDoNotPostRequest;
use crate::application::usecases::ticket::update::{
    DiscountChoice, ParticipantChoice, UpdateTicketRequest,
};
use crate::application::usecases::ticket::without_harvest::ChooseWithoutHarvestRequest;
use crate::application::usecases::ticket::{
    TicketLabels, sees_balance_quantity, sees_exit, sees_title_amounts,
};
use crate::enterprise::entities::participant_alias::ParticipantAlias;
use crate::enterprise::entities::product_alias::ProductAlias;
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::entities::scale_change::ScaleChange;
use crate::enterprise::entities::scale_removal::ScaleRemoval;
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::entities::ticket_change::{CorrectionSource, FieldChange, FieldValue};
use crate::enterprise::value_objects::awaiting_alert::valid_catch_up_id;
use crate::enterprise::value_objects::deletion_reason::{DeletionReason, DeletionReasonCode};
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::do_not_post::{CoveringExitKind, DoNotPost};
use crate::enterprise::value_objects::manual_ticket::{
    ManualApproval, ManualReason, ManualTicketData,
};
use crate::enterprise::value_objects::plate::Plate;
use crate::enterprise::value_objects::residue::ResidueAnswer;
use crate::enterprise::value_objects::scale_review::{
    EventActor, EventActorKind, RemovalEventKind, RemovalOrigin, RemovalOutcome, ReviewReason,
    ScaleRemovalStatus,
};
use crate::enterprise::value_objects::scale_review::{RedoMatch, RedoStatus, ScaleChangeStatus};
use crate::enterprise::value_objects::stock_status::StockStatus;
use crate::enterprise::value_objects::ticket_link::{TicketLink, TicketLinkKind, TitleRole};
use crate::enterprise::value_objects::weights::kilograms;
use crate::infra::database::field_changes::value_json;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DirectionData {
    Inbound,
    Outbound,
}

impl From<Direction> for DirectionData {
    fn from(direction: Direction) -> Self {
        match direction {
            Direction::Inbound => DirectionData::Inbound,
            Direction::Outbound => DirectionData::Outbound,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StockStatusData {
    Skipped,
    AwaitingLinks,
    Requested,
    Posted,
    Rejected,
    ReversalRequested,
    Reverted,
}

impl From<StockStatus> for StockStatusData {
    fn from(status: StockStatus) -> Self {
        match status {
            StockStatus::Skipped => StockStatusData::Skipped,
            StockStatus::AwaitingLinks => StockStatusData::AwaitingLinks,
            StockStatus::Requested => StockStatusData::Requested,
            StockStatus::Posted => StockStatusData::Posted,
            StockStatus::Rejected => StockStatusData::Rejected,
            StockStatus::ReversalRequested => StockStatusData::ReversalRequested,
            StockStatus::Reverted => StockStatusData::Reverted,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ImportedCodeBody {
    #[serde(default)]
    #[schema(example = "3")]
    external_id: Option<String>,
    #[serde(default)]
    #[schema(example = "SOJA")]
    name: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ImportedParticipantBody {
    #[schema(example = "producer")]
    partner_type: String,
    #[serde(default)]
    #[schema(example = "15")]
    external_id: Option<String>,
    #[serde(default)]
    #[schema(example = "Magno")]
    name: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ImportedDiscountBody {
    #[serde(default)]
    #[schema(example = "1")]
    external_id: Option<String>,
    #[serde(default)]
    #[schema(example = "Umidade")]
    name: Option<String>,
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "18.0")]
    measured_value: Option<Decimal>,
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "3.0")]
    discount_percentage: Option<Decimal>,
    #[schema(value_type = String, example = "540.5")]
    weight_kg: Decimal,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterTicketBody {
    scale_id: Uuid,
    #[schema(example = "9001")]
    external_id: String,
    #[schema(example = "48213")]
    scale_code: String,
    #[schema(example = "inbound")]
    direction: String,
    #[schema(example = 15_000)]
    tare_weight_kg: i32,
    #[schema(example = 33_000)]
    gross_weight_kg: i32,
    #[schema(example = "2026-10-13T14:20:00-03:00")]
    first_weighing_at: DateTime<Utc>,
    #[schema(example = "2026-10-13T14:55:00-03:00")]
    second_weighing_at: DateTime<Utc>,
    #[serde(default)]
    #[schema(example = "ABC1D23")]
    tractor_plate: Option<String>,
    #[serde(default)]
    trailer_plates: Option<Vec<String>>,
    #[serde(default)]
    product: Option<ImportedCodeBody>,
    #[serde(default)]
    participants: Option<Vec<ImportedParticipantBody>>,
    #[serde(default)]
    discounts: Option<Vec<ImportedDiscountBody>>,
    #[serde(default)]
    third_party: Option<bool>,
    #[serde(default)]
    #[schema(example = "balanca-1-9001-1")]
    event_id: Option<String>,
    #[serde(default)]
    #[schema(example = "2026-10-14T09:10:00-03:00")]
    changed_at_scale_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ParticipantChoicesBody {
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    producer: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    customer: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    carrier: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    driver: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    grain_merchant: Option<Option<Uuid>>,
}

impl ParticipantChoicesBody {
    fn roles(self) -> Vec<(PartnerType, Option<Uuid>)> {
        [
            (PartnerType::Producer, self.producer),
            (PartnerType::Customer, self.customer),
            (PartnerType::Carrier, self.carrier),
            (PartnerType::Driver, self.driver),
            (PartnerType::GrainMerchant, self.grain_merchant),
        ]
        .into_iter()
        .filter_map(|(partner_type, choice)| choice.map(|id| (partner_type, id)))
        .collect()
    }

    fn choices(self) -> Vec<ParticipantChoice> {
        [
            (PartnerType::Producer, self.producer),
            (PartnerType::Customer, self.customer),
            (PartnerType::Carrier, self.carrier),
            (PartnerType::Driver, self.driver),
            (PartnerType::GrainMerchant, self.grain_merchant),
        ]
        .into_iter()
        .filter_map(|(partner_type, choice)| {
            choice.map(|alias_id| ParticipantChoice {
                partner_type,
                alias_id,
            })
        })
        .collect()
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DiscountChoiceBody {
    alias_id: Uuid,
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "18.0")]
    measured_value: Option<Decimal>,
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "3.0")]
    discount_percentage: Option<Decimal>,
    #[schema(value_type = String, example = "540.5")]
    weight_kg: Decimal,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateTicketBody {
    #[serde(default)]
    #[schema(example = "Placa digitada errada")]
    reason: Option<String>,
    scale_code: Option<String>,
    #[schema(example = "inbound")]
    direction: Option<String>,
    tare_weight_kg: Option<i32>,
    gross_weight_kg: Option<i32>,
    first_weighing_at: Option<DateTime<Utc>>,
    second_weighing_at: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    tractor_plate: Option<Option<String>>,
    trailer_plates: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    product: Option<Option<Uuid>>,
    participants: Option<ParticipantChoicesBody>,
    discounts: Option<Vec<DiscountChoiceBody>>,
    third_party: Option<bool>,
    product_id: Option<Uuid>,
    partners: Option<ParticipantChoicesBody>,
    own_stock: Option<bool>,
    manual_discounts: Option<ManualDiscountsBody>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, example = "000123")]
    source_document: Option<Option<String>>,
    weight_confirmed: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RepostTicketBody {
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    harvest_id: Option<Option<Uuid>>,
    /// "Lançar mesmo assim": the person saw the `possible_duplicate` warning and it is another load. Only a user may send `true`; the assistant, only after the person says so and in a confirmed preview.
    #[serde(default)]
    post_anyway: bool,
    /// Why the harvest changed, for the history: mandatory (3 to 10,000 characters) when an exit is sent to a `harvest_id` the ticket doesn't have yet.
    #[schema(example = "Preferência do produtor")]
    reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CoveringExitKindData {
    Movement,
    ManualTicket,
}

impl From<CoveringExitKind> for CoveringExitKindData {
    fn from(kind: CoveringExitKind) -> Self {
        match kind {
            CoveringExitKind::Movement => CoveringExitKindData::Movement,
            CoveringExitKind::ManualTicket => CoveringExitKindData::ManualTicket,
        }
    }
}

impl From<CoveringExitKindData> for CoveringExitKind {
    fn from(kind: CoveringExitKindData) -> Self {
        match kind {
            CoveringExitKindData::Movement => CoveringExitKind::Movement,
            CoveringExitKindData::ManualTicket => CoveringExitKind::ManualTicket,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MarkDoNotPostBody {
    covered_by: Option<CoveringExitKindData>,
    covered_by_id: Option<Uuid>,
    #[schema(example = "Venda digitada antes da balança voltar")]
    reason: Option<String>,
    /// The `difference_kg` the person saw in `covering-exits`, with its sign; not sent when it is zero.
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "500")]
    confirmed_difference_kg: Option<Decimal>,
    moved_from_ticket_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveTicketBody {
    #[schema(example = "Pesagem repetida")]
    reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UndoDoNotPostBody {
    #[schema(example = "A venda digitada era de outra carga")]
    reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RevertTicketBody {
    #[schema(example = "Peso digitado errado")]
    reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ApproveSingleDiscountBody {
    #[schema(example = "Conferido: esta carga só teve umidade")]
    reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckTicketWeightBody {
    #[schema(example = 62000)]
    gross_weight_kg: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CoveredTicketData {
    ticket_id: Uuid,
    #[schema(example = "1234")]
    scale_code: String,
    #[schema(example = "30000")]
    weight_kg: String,
    removed_at_scale: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CoveringExitData {
    covered_by: CoveringExitKindData,
    covered_by_id: Uuid,
    #[schema(required = true, example = "M-12")]
    code: Option<String>,
    occurred_at: DateTime<Utc>,
    #[schema(required = true)]
    partner_id: Option<Uuid>,
    #[schema(required = true, example = "Ana Souza")]
    partner_name: Option<String>,
    #[schema(required = true, example = "30000")]
    quantity_kg: Option<String>,
    #[schema(required = true, example = "30000")]
    free_kg: Option<String>,
    #[schema(required = true, example = "500")]
    difference_kg: Option<String>,
    covers: Vec<CoveredTicketData>,
    #[schema(required = true)]
    moved_from_ticket_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CoveringExitListBody {
    data: Vec<CoveringExitData>,
    /// There are more exits than the 50 nearest of each kind, which are the ones read.
    has_more: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketDoNotPostExitData {
    occurred_at: DateTime<Utc>,
    #[schema(required = true, example = "M-12")]
    code: Option<String>,
    #[schema(required = true)]
    partner_id: Option<Uuid>,
    #[schema(required = true, example = "Ana Souza")]
    partner_name: Option<String>,
    #[schema(required = true, example = "30000")]
    quantity_kg: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketDoNotPostData {
    covered_by: CoveringExitKindData,
    covered_by_id: Uuid,
    marked_at: DateTime<Utc>,
    user_id: Uuid,
    #[schema(required = true, example = "Ana Souza")]
    user_name: Option<String>,
    #[schema(example = "Venda digitada antes da balança voltar")]
    reason: String,
    #[schema(required = true, example = "29500")]
    covered_quantity_kg: Option<String>,
    /// How much more the ticket weighs now than what the exit had left when it was marked; `null` when it doesn't.
    #[schema(required = true, example = "500")]
    difference_kg: Option<String>,
    /// What the exit has left now, for a ticket lighter than what it had; `null` for the others and once nothing is left. Only in `GET /tickets` and `GET /tickets/{id}`.
    #[schema(required = true, example = "30000")]
    exit_free_kg: Option<String>,
    /// Only in `GET /tickets` and `GET /tickets/{id}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    exit: Option<TicketDoNotPostExitData>,
}

impl TicketDoNotPostData {
    fn new(ticket: &Ticket, mark: &DoNotPost, labels: &TicketLabels, actor: &Actor) -> Self {
        let visible = sees_exit(actor, mark.covered_by);
        let kg = |grams: i64| kilograms(grams).to_string();
        let above_zero = |grams: &i64| visible && *grams > 0;
        let exit = labels.exit(mark.covered_by_id);
        let difference = ticket.covered_difference_grams();
        let partner_id = exit.and_then(|exit| exit.partner_id).filter(|_| visible);
        Self {
            covered_by: mark.covered_by.into(),
            covered_by_id: mark.covered_by_id,
            marked_at: mark.at,
            user_id: mark.user_id,
            user_name: labels.user_name(mark.user_id).map(str::to_string),
            reason: mark.reason.clone(),
            covered_quantity_kg: mark.covered_quantity_grams.filter(|_| visible).map(kg),
            difference_kg: difference.filter(above_zero).map(kg),
            exit_free_kg: exit
                .filter(|_| difference.is_some_and(|grams| grams < 0))
                .map(|exit| exit.free_grams(None))
                .filter(above_zero)
                .map(kg),
            exit: exit.map(|exit| TicketDoNotPostExitData {
                occurred_at: exit.occurred_at,
                code: exit.code.clone(),
                partner_id,
                partner_name: partner_id
                    .and_then(|id| labels.partner_name(id))
                    .map(str::to_string),
                quantity_kg: visible.then(|| kg(exit.quantity_grams)),
            }),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketProductData {
    #[schema(required = true, example = "SOJA")]
    name: Option<String>,
    alias_id: Uuid,
    #[schema(required = true, example = "3")]
    external_id: Option<String>,
    #[schema(required = true)]
    product_id: Option<Uuid>,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(required = true, example = "grain")]
    product_category: Option<String>,
    #[schema(required = true, example = "soybean")]
    product_subcategory: Option<String>,
    #[schema(required = true, example = "kilogram")]
    product_unit: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketParticipantData {
    partner_type: PartnerType,
    #[schema(required = true, example = "Magno")]
    name: Option<String>,
    alias_id: Uuid,
    #[schema(required = true, example = "15")]
    external_id: Option<String>,
    #[schema(required = true)]
    partner_id: Option<Uuid>,
    #[schema(required = true, example = "Magno Antonio da Silva")]
    partner_name: Option<String>,
    own_stock: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketDiscountData {
    #[schema(required = true, example = "Umidade")]
    name: Option<String>,
    alias_id: Uuid,
    #[schema(required = true, example = "1")]
    external_id: Option<String>,
    #[schema(required = true, example = "18")]
    measured_value: Option<String>,
    #[schema(required = true, example = "3")]
    discount_percentage: Option<String>,
    #[schema(example = "540.5")]
    weight_kg: String,
}

macro_rules! data_enum {
    ($data:ident, $domain:ident, { $($variant:ident),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
        #[serde(rename_all = "snake_case")]
        pub enum $data {
            $($variant),+
        }

        impl From<$domain> for $data {
            fn from(value: $domain) -> Self {
                match value {
                    $($domain::$variant => $data::$variant),+
                }
            }
        }
    };
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketCorrectionData {
    corrected_at: DateTime<Utc>,
    #[schema(required = true)]
    user_id: Option<Uuid>,
    #[schema(required = true, example = "Ana Souza")]
    user_name: Option<String>,
    #[schema(example = "Placa digitada errada")]
    reason: String,
    #[schema(example = json!(["tractor_plate"]))]
    fields: Vec<String>,
    source: CorrectionSourceData,
    #[schema(required = true)]
    changes: Option<Vec<FieldChangeData>>,
    #[schema(required = true)]
    scale_change_id: Option<Uuid>,
}

data_enum!(CorrectionSourceData, CorrectionSource, {
    User,
    Scale,
    ScaleTransport,
    ScaleRedo,
});

#[derive(Debug, Serialize, ToSchema)]
pub struct FieldChangeData {
    #[schema(example = "gross_weight_kg")]
    field: String,
    #[schema(example = json!("34300"))]
    before: serde_json::Value,
    #[schema(example = json!("34180"))]
    after: serde_json::Value,
}

fn alias_value(alias_id: Uuid, external_id: Option<&str>, name: Option<&str>) -> serde_json::Value {
    serde_json::json!({ "alias_id": alias_id, "external_id": external_id, "name": name })
}

fn field_value(value: &FieldValue, labels: &TicketLabels) -> serde_json::Value {
    let aliases = labels.aliases();
    match value {
        FieldValue::Product(Some(product)) => {
            let alias = aliases.product(product.alias_id());
            alias_value(
                product.alias_id(),
                alias.map(ProductAlias::external_id),
                product.name().or(alias.and_then(ProductAlias::name)),
            )
        }
        FieldValue::Participant(Some(participant)) => {
            let alias = aliases.participant(participant.alias_id());
            alias_value(
                participant.alias_id(),
                alias.map(ParticipantAlias::external_id),
                alias.and_then(ParticipantAlias::name),
            )
        }
        other => value_json(other),
    }
}

fn field_changes(changes: &[FieldChange], labels: &TicketLabels) -> Vec<FieldChangeData> {
    changes
        .iter()
        .map(|change| FieldChangeData {
            field: change.field.clone(),
            before: field_value(&change.before, labels),
            after: field_value(&change.after, labels),
        })
        .collect()
}

data_enum!(ScaleChangeStatusData, ScaleChangeStatus, {
    Open,
    InReview,
    Reverting,
    Applied,
    Declined,
    Superseded,
});

#[derive(Debug, Serialize, ToSchema)]
pub struct ScaleChangeData {
    id: Uuid,
    status: ScaleChangeStatusData,
    detected_at: DateTime<Utc>,
    #[schema(required = true)]
    changed_at_scale_at: Option<DateTime<Utc>>,
    reasons: Vec<ScaleReviewReasonData>,
    changes: Vec<FieldChangeData>,
    links: Vec<TicketLinkData>,
    /// When `links` was last read; null while it was not, so an empty list is not "nothing linked"
    /// yet. Producer purchases are not checked.
    #[schema(required = true)]
    links_checked_at: Option<DateTime<Utc>>,
    automatic: bool,
    #[schema(required = true)]
    reversed_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    applied_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    resolved_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    resolved_by: Option<RemovalPersonData>,
    /// Why the person accepted or kept; null on a change decided before the reason was asked.
    #[schema(required = true, example = "Conferi com o ticket de papel")]
    decision_reason: Option<String>,
    /// The month (`yyyy-MM`) closed in the financeiro that keeps the change from being applied
    /// until it is reopened.
    #[schema(required = true, example = "2026-11")]
    closed_month: Option<String>,
}

fn month_text(month: NaiveDate) -> String {
    month.format("%Y-%m").to_string()
}

impl ScaleChangeData {
    fn new(
        ticket: &Ticket,
        change: &ScaleChange,
        labels: &TicketLabels,
        amounts_visible: bool,
    ) -> Self {
        Self {
            closed_month: labels
                .aliases()
                .closed_for_change(ticket, change)
                .filter(|_| {
                    matches!(
                        change.status(),
                        ScaleChangeStatus::Open | ScaleChangeStatus::InReview
                    )
                })
                .map(month_text),
            id: change.id(),
            status: change.status().into(),
            detected_at: change.detected_at(),
            changed_at_scale_at: change.changed_at_scale_at(),
            reasons: change
                .reasons()
                .iter()
                .map(|&reason| reason.into())
                .collect(),
            changes: field_changes(change.changes(), labels),
            links: change
                .links()
                .iter()
                .map(|link| {
                    if amounts_visible {
                        TicketLinkData::new(link)
                    } else {
                        TicketLinkData::new(&link.without_amounts())
                    }
                })
                .collect(),
            links_checked_at: change.links_checked_at(),
            automatic: change.automatic(),
            reversed_at: change.reversed_at(),
            applied_at: change.applied_at(),
            resolved_at: change.resolved_at(),
            resolved_by: change
                .resolved_by_user_id()
                .map(|user_id| RemovalPersonData {
                    user_id,
                    name: user_name(Some(user_id), labels),
                }),
            decision_reason: change.decision_reason().map(str::to_string),
        }
    }
}

data_enum!(RedoStatusData, RedoStatus, { Suggested, Confirmed, Rejected });

data_enum!(RedoMatchData, RedoMatch, {
    ScaleCode,
    TractorPlate,
    FirstWeighingAt,
    Manual,
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RedoRoleData {
    Old,
    New,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ScaleRedoData {
    id: Uuid,
    role: RedoRoleData,
    status: RedoStatusData,
    other_ticket_id: Uuid,
    #[schema(example = "1201")]
    other_scale_code: String,
    #[schema(example = "120")]
    difference_kg: String,
    matched_on: Vec<RedoMatchData>,
    paired_at: DateTime<Utc>,
    #[schema(required = true)]
    confirmed_by: Option<RemovalActorData>,
    #[schema(required = true)]
    other_removed_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    rejected_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    rejected_by: Option<RemovalPersonData>,
}

impl ScaleRedoData {
    fn new(ticket_id: Uuid, view: &RedoView, labels: &TicketLabels) -> Self {
        let redo = &view.redo;
        let old = redo.old_ticket_id() == ticket_id;
        Self {
            id: redo.id(),
            role: if old {
                RedoRoleData::Old
            } else {
                RedoRoleData::New
            },
            status: redo.status().into(),
            other_ticket_id: if old {
                redo.new_ticket_id()
            } else {
                redo.old_ticket_id()
            },
            other_scale_code: view.other_scale_code.clone(),
            difference_kg: kilograms(view.difference_grams).to_string(),
            matched_on: redo
                .matched_on()
                .iter()
                .map(|&matched| matched.into())
                .collect(),
            paired_at: match redo.status() {
                RedoStatus::Confirmed => redo.resolved_at().unwrap_or(redo.suggested_at()),
                RedoStatus::Suggested | RedoStatus::Rejected => redo.suggested_at(),
            },
            confirmed_by: (redo.status() == RedoStatus::Confirmed).then(|| {
                RemovalActorData::new(
                    match redo.resolved_by_user_id() {
                        Some(user_id) => EventActor::user(user_id),
                        None => EventActor::system(),
                    },
                    labels,
                )
            }),
            other_removed_at: view.other_removed_at,
            rejected_at: (redo.status() == RedoStatus::Rejected)
                .then(|| redo.resolved_at())
                .flatten(),
            rejected_by: (redo.status() == RedoStatus::Rejected)
                .then(|| redo.resolved_by_user_id())
                .flatten()
                .map(|user_id| RemovalPersonData {
                    user_id,
                    name: user_name(Some(user_id), labels),
                }),
        }
    }
}

/// A ticket with the same tractor plate, direction and Brasília day of the second weighing: between scale tickets, one of the two marked "Não lançar"; between a manual and a scale one, the one already posted or on its way.
#[derive(Debug, Serialize, ToSchema)]
pub struct TicketPossibleDuplicateData {
    ticket_id: Uuid,
    #[schema(example = "1234")]
    scale_code: String,
    /// Whether the other ticket is the one marked "Não lançar".
    do_not_post: bool,
    /// Whether the other ticket is deleted at the scale now (not returned nor kept).
    removed_at_scale: bool,
}

impl TicketPossibleDuplicateData {
    fn of(ticket_id: Uuid, found: &[PossibleDuplicate]) -> Vec<Self> {
        found
            .iter()
            .filter(|other| other.ticket_id == ticket_id)
            .map(|other| Self {
                ticket_id: other.other_id,
                scale_code: other.other_code.clone(),
                do_not_post: other.other_do_not_post,
                removed_at_scale: other.other_removed_at_scale,
            })
            .collect()
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OldTicketInReviewData {
    ticket_id: Uuid,
    #[schema(example = "48213")]
    scale_code: String,
}

impl OldTicketInReviewData {
    fn of(ticket_id: Uuid, held: &[HeldTicket]) -> Option<Self> {
        held.iter()
            .find(|held| held.ticket_id == ticket_id)
            .map(|held| Self {
                ticket_id: held.old_id,
                scale_code: held.old_code.clone(),
            })
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketResidueData {
    #[schema(example = "600")]
    weight_kg: String,
    product_id: Uuid,
    #[schema(required = true, example = "Resíduo de Milho")]
    product_name: Option<String>,
    movement_id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ResidueSkippedData {
    NoResidueProduct,
    ResidueProductUnavailable,
}

impl From<ResidueSkipped> for ResidueSkippedData {
    fn from(skipped: ResidueSkipped) -> Self {
        match skipped {
            ResidueSkipped::NoResidueProduct => Self::NoResidueProduct,
            ResidueSkipped::ResidueProductUnavailable => Self::ResidueProductUnavailable,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketNegativeBalanceData {
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    #[schema(required = true, example = "-2540.5")]
    quantity_kg: Option<String>,
    /// Whose balance it is and of which product, as posted: the ticket's codes may be linked to others since. Absent when not known
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    of: Option<NegativeBalanceOfData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NegativeBalanceOfData {
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(required = true, example = "grain")]
    product_category: Option<String>,
    /// The company's own stock, with no partner
    own_stock: bool,
    #[schema(required = true)]
    partner_id: Option<Uuid>,
    #[schema(required = true, example = "João da Silva")]
    partner_name: Option<String>,
}

impl NegativeBalanceOfData {
    fn new(moved: MovedStock, labels: &TicketLabels) -> Self {
        let product = labels.product(moved.product_id);
        Self {
            product_id: moved.product_id,
            product_name: product.map(|product| product.name.clone()),
            product_category: product.map(|product| product.category.clone()),
            own_stock: moved.owner_id.is_none(),
            partner_id: moved.owner_id,
            partner_name: moved
                .owner_id
                .and_then(|id| labels.partner_name(id))
                .map(str::to_string),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScaleRemovalStatusData {
    Open,
    Reverting,
    InReview,
    Excluded,
    Kept,
    Returned,
}

impl From<ScaleRemovalStatus> for ScaleRemovalStatusData {
    fn from(status: ScaleRemovalStatus) -> Self {
        match status {
            ScaleRemovalStatus::Open => ScaleRemovalStatusData::Open,
            ScaleRemovalStatus::Reverting => ScaleRemovalStatusData::Reverting,
            ScaleRemovalStatus::InReview => ScaleRemovalStatusData::InReview,
            ScaleRemovalStatus::Excluded => ScaleRemovalStatusData::Excluded,
            ScaleRemovalStatus::Kept => ScaleRemovalStatusData::Kept,
            ScaleRemovalStatus::Returned => ScaleRemovalStatusData::Returned,
        }
    }
}

data_enum!(ScaleReviewReasonData, ReviewReason, {
    AutoOff,
    Backlog,
    InsufficientStock,
    StockRejected,
    Linked,
    DailyCap,
    LinkedAfterReversal,
    ProducerChange,
    ProductChange,
    CustomerChange,
    DirectionChange,
    ThirdPartyChange,
    DateOtherHarvest,
    HarvestUnknown,
    MonthClosed,
});

data_enum!(RemovalOriginData, RemovalOrigin, { AppReport, Reconciliation });

data_enum!(TicketLinkKindData, TicketLinkKind, {
    Nfe,
    Sale,
    Withdrawal,
    Purchase,
    Freight,
    ServiceContract,
    HarvestClosing,
    ClosedHarvest,
    Title,
});

data_enum!(TitleRoleData, TitleRole, {
    PurchasePayable,
    SaleReceivable,
    WithdrawalFee,
    Other,
});

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketLinkDetailData {
    #[schema(required = true)]
    contract_id: Option<Uuid>,
    #[schema(required = true, example = "CT-7")]
    contract_number: Option<String>,
    fixation_ids: Vec<Uuid>,
    #[schema(required = true)]
    title_id: Option<Uuid>,
    #[schema(required = true)]
    title_role: Option<TitleRoleData>,
    #[schema(required = true)]
    title_amount_cents: Option<i64>,
    #[schema(required = true)]
    title_settled_cents: Option<i64>,
    /// The part of `title_settled_cents` deducted from a contract's advance, which goes back to it
    /// when the posting is undone; absent when nothing is
    #[serde(skip_serializing_if = "Option::is_none")]
    title_advance_cents: Option<i64>,
    #[schema(required = true, example = "1520")]
    number: Option<String>,
    #[schema(required = true, example = "1")]
    series: Option<String>,
    #[schema(required = true, example = "authorized")]
    status: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketLinkData {
    kind: TicketLinkKindData,
    #[schema(required = true, example = "CT-7")]
    reference: Option<String>,
    #[schema(required = true)]
    record_id: Option<Uuid>,
    #[schema(required = true)]
    detail: Option<TicketLinkDetailData>,
}

impl TicketLinkData {
    fn new(link: &TicketLink) -> Self {
        Self {
            kind: link.kind.into(),
            reference: link.reference.clone(),
            record_id: link.record_id,
            detail: link.detail.as_ref().map(|detail| TicketLinkDetailData {
                contract_id: detail.contract_id,
                contract_number: detail.contract_number.clone(),
                fixation_ids: detail.fixation_ids.clone(),
                title_id: detail.title_id,
                title_role: detail.title_role.map(Into::into),
                title_amount_cents: detail.title_amount_cents,
                title_settled_cents: detail.title_settled_cents,
                title_advance_cents: detail.title_advance_cents,
                number: detail.number.clone(),
                series: detail.series.clone(),
                status: detail.status.clone(),
            }),
        }
    }
}

data_enum!(RemovalOutcomeData, RemovalOutcome, {
    Pending,
    ReversedBySystem,
    ReversedInReview,
    NotInStock,
    AlreadyReversed,
    Kept,
    Returned,
    ReturnedReposted,
});

data_enum!(RemovalEventKindData, RemovalEventKind, {
    Detected,
    ToReview,
    ReversalRequested,
    Reversed,
    Excluded,
    Kept,
    Returned,
    Reposted,
    ReasonSet,
    ReasonChanged,
});

data_enum!(EventActorKindData, EventActorKind, { User, System, Integration });

#[derive(Debug, Serialize, ToSchema)]
pub struct RemovalActorData {
    kind: EventActorKindData,
    #[schema(required = true)]
    user_id: Option<Uuid>,
    #[schema(required = true, example = "Ana Souza")]
    name: Option<String>,
}

impl RemovalActorData {
    fn new(actor: EventActor, labels: &TicketLabels) -> Self {
        Self {
            kind: actor.kind.into(),
            user_id: actor.user_id,
            name: user_name(actor.user_id, labels),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RemovalPersonData {
    user_id: Uuid,
    #[schema(required = true, example = "Ana Souza")]
    name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ScaleRemovalEventData {
    at: DateTime<Utc>,
    kind: RemovalEventKindData,
    actor: RemovalActorData,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<DeletionReasonData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason_note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    before_reason: Option<DeletionReasonData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    before_note: Option<String>,
}

fn user_name(user_id: Option<Uuid>, labels: &TicketLabels) -> Option<String> {
    user_id
        .and_then(|id| labels.user_name(id))
        .map(str::to_string)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeletionReasonData {
    Duplicate,
    WrongProducer,
    WrongProduct,
    WrongWeightRedone,
    TruckCancelled,
    Test,
    Redone,
    Other,
}

impl From<DeletionReasonCode> for DeletionReasonData {
    fn from(code: DeletionReasonCode) -> Self {
        match code {
            DeletionReasonCode::Duplicate => DeletionReasonData::Duplicate,
            DeletionReasonCode::WrongProducer => DeletionReasonData::WrongProducer,
            DeletionReasonCode::WrongProduct => DeletionReasonData::WrongProduct,
            DeletionReasonCode::WrongWeightRedone => DeletionReasonData::WrongWeightRedone,
            DeletionReasonCode::TruckCancelled => DeletionReasonData::TruckCancelled,
            DeletionReasonCode::Test => DeletionReasonData::Test,
            DeletionReasonCode::Redone => DeletionReasonData::Redone,
            DeletionReasonCode::Other => DeletionReasonData::Other,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ScaleRemovalData {
    id: Uuid,
    status: ScaleRemovalStatusData,
    origin: RemovalOriginData,
    outcome: RemovalOutcomeData,
    detected_at: DateTime<Utc>,
    #[schema(required = true)]
    removed_at_scale_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    removed_by_scale_user: Option<String>,
    reasons: Vec<ScaleReviewReasonData>,
    links: Vec<TicketLinkData>,
    /// When `links` was last read; null while it was not, so an empty list is not "nothing linked"
    /// yet. Producer purchases are not checked.
    #[schema(required = true)]
    links_checked_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    reason: Option<DeletionReasonData>,
    #[schema(required = true, example = "Pesagem de calibração da balança")]
    reason_note: Option<String>,
    #[schema(required = true)]
    reason_set_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    reason_set_by: Option<RemovalActorData>,
    #[schema(required = true)]
    reversed_at: Option<DateTime<Utc>>,
    automatic: bool,
    #[schema(required = true)]
    resolved_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    resolved_by: Option<RemovalPersonData>,
    #[schema(required = true)]
    returned_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    reposted_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    events: Option<Vec<ScaleRemovalEventData>>,
}

impl ScaleRemovalData {
    fn new(
        removal: &ScaleRemoval,
        labels: &TicketLabels,
        with_events: bool,
        amounts_visible: bool,
    ) -> Self {
        let reason_set_by = removal
            .reason()
            .map(|_| match removal.reason_set_by_user_id() {
                Some(user_id) => EventActor::user(user_id),
                None => EventActor::system(),
            });
        Self {
            id: removal.id(),
            status: removal.status().into(),
            origin: removal.origin().into(),
            outcome: removal.outcome().into(),
            detected_at: removal.detected_at(),
            removed_at_scale_at: removal.removed_at_scale_at(),
            removed_by_scale_user: removal.removed_by_scale_user().map(str::to_string),
            reasons: removal
                .reasons()
                .iter()
                .map(|&reason| reason.into())
                .collect(),
            links: removal
                .links()
                .iter()
                .map(|link| {
                    if amounts_visible {
                        TicketLinkData::new(link)
                    } else {
                        TicketLinkData::new(&link.without_amounts())
                    }
                })
                .collect(),
            links_checked_at: removal.links_checked_at(),
            reason: removal.reason().map(|reason| reason.code().into()),
            reason_note: removal
                .reason()
                .and_then(DeletionReason::note)
                .map(str::to_string),
            reason_set_at: removal.reason_set_at(),
            reason_set_by: reason_set_by.map(|actor| RemovalActorData::new(actor, labels)),
            reversed_at: removal.reversed_at(),
            automatic: removal.automatic(),
            resolved_at: removal.resolved_at(),
            resolved_by: removal
                .resolved_by_user_id()
                .map(|user_id| RemovalPersonData {
                    user_id,
                    name: user_name(Some(user_id), labels),
                }),
            returned_at: removal.returned_at(),
            reposted_at: removal.reposted_at(),
            events: with_events.then(|| {
                removal
                    .events()
                    .iter()
                    .map(|event| ScaleRemovalEventData {
                        at: event.at(),
                        kind: event.kind().into(),
                        actor: RemovalActorData::new(event.actor(), labels),
                        reason: event.reason().map(|reason| reason.code().into()),
                        reason_note: event
                            .reason()
                            .and_then(DeletionReason::note)
                            .map(str::to_string),
                        before_reason: event.before_reason().map(|reason| reason.code().into()),
                        before_note: event
                            .before_reason()
                            .and_then(DeletionReason::note)
                            .map(str::to_string),
                    })
                    .collect()
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TicketOriginData {
    Scale,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ManualReasonData {
    ScaleDown,
    OtherScale,
    PaperTicket,
    Other,
}

impl From<&ManualReason> for ManualReasonData {
    fn from(reason: &ManualReason) -> Self {
        match reason {
            ManualReason::ScaleDown => ManualReasonData::ScaleDown,
            ManualReason::OtherScale => ManualReasonData::OtherScale,
            ManualReason::PaperTicket => ManualReasonData::PaperTicket,
            ManualReason::Other(_) => ManualReasonData::Other,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ManualApprovalStatusData {
    Waiting,
    Approved,
    Refused,
}

/// Where a manual ticket is in the approval by a responsible person.
#[derive(Debug, Serialize, ToSchema)]
pub struct ManualApprovalData {
    status: ManualApprovalStatusData,
    /// What the approval or the refusal sends back: who decides answers for what they read
    #[schema(example = 3)]
    version: i32,
    #[schema(required = true)]
    decided_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    decided_by_user_id: Option<Uuid>,
    #[schema(required = true, example = "Ana Souza")]
    decided_by_name: Option<String>,
    /// Why it was refused
    #[schema(required = true, example = "O peso não confere com o papel")]
    reason: Option<String>,
}

impl ManualApprovalData {
    fn new(approval: &ManualApproval, version: i32, labels: &TicketLabels) -> Option<Self> {
        let decision = approval.decision();
        Some(Self {
            status: match approval {
                ManualApproval::NotRequired => return None,
                ManualApproval::Waiting => ManualApprovalStatusData::Waiting,
                ManualApproval::Approved(_) => ManualApprovalStatusData::Approved,
                ManualApproval::Refused(..) => ManualApprovalStatusData::Refused,
            },
            version,
            decided_at: decision.map(|decision| decision.at),
            decided_by_user_id: decision.map(|decision| decision.user_id),
            decided_by_name: decision
                .and_then(|decision| labels.user_name(decision.user_id))
                .map(str::to_string),
            reason: approval.refusal_reason().map(str::to_string),
        })
    }
}

/// The manual data of a manual ticket. The list carries only `number`,
/// `reason`, and `source_document`; the answers of one ticket carry every
/// field.
#[derive(Debug, Serialize, ToSchema)]
pub struct TicketManualData {
    #[schema(example = 12)]
    number: i64,
    reason: ManualReasonData,
    #[schema(required = true, example = "000123")]
    source_document: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>, example = "Balança da filial em manutenção")]
    reason_text: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    created_by_user_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>, example = "Ana Souza")]
    created_by_name: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    via_assistant: Option<bool>,
    /// Absent on a ticket typed before the approval existed, which counts as approved
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    approval: Option<ManualApprovalData>,
}

impl TicketManualData {
    fn new(manual: &ManualTicketData, version: i32, labels: &TicketLabels, detail: bool) -> Self {
        Self {
            number: manual.number,
            reason: (&manual.reason).into(),
            source_document: manual
                .source_document
                .as_ref()
                .map(|document| document.text().to_string()),
            reason_text: detail.then(|| manual.reason.text().map(str::to_string)),
            created_by_user_id: detail.then_some(manual.created_by_user_id),
            created_by_name: detail.then(|| {
                labels
                    .user_name(manual.created_by_user_id)
                    .map(str::to_string)
            }),
            via_assistant: detail.then_some(manual.via_assistant),
            approval: detail
                .then(|| ManualApprovalData::new(&manual.approval, version, labels))
                .flatten(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketRemovalData {
    /// `null` on a ticket removed before the reason was asked
    #[schema(required = true, example = "Pesagem repetida")]
    reason: Option<String>,
    #[schema(required = true)]
    user_id: Option<Uuid>,
    #[schema(required = true, example = "Ana Souza")]
    user_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketSingleDiscountApprovalData {
    approved_at: DateTime<Utc>,
    user_id: Uuid,
    #[schema(required = true, example = "Ana Souza")]
    user_name: Option<String>,
    #[schema(example = "Conferido: esta carga só teve umidade")]
    reason: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketSingleDiscountData {
    #[schema(required = true)]
    approval: Option<TicketSingleDiscountApprovalData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketWeightCheckedData {
    checked_at: DateTime<Utc>,
    user_id: Uuid,
    #[schema(required = true, example = "Ana Souza")]
    user_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketWeightCheckData {
    #[schema(required = true)]
    checked: Option<TicketWeightCheckedData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketData {
    id: Uuid,
    #[schema(required = true)]
    scale_id: Option<Uuid>,
    #[schema(required = true, example = "Balança da matriz")]
    scale_name: Option<String>,
    #[schema(required = true)]
    scale_responsible_user_id: Option<Uuid>,
    #[schema(required = true, example = "Ana Souza")]
    scale_responsible_name: Option<String>,
    #[schema(example = "9001")]
    external_id: String,
    #[schema(example = "48213")]
    scale_code: String,
    direction: DirectionData,
    #[schema(example = 15_000)]
    tare_weight_kg: i32,
    #[schema(example = 33_000)]
    gross_weight_kg: i32,
    #[schema(example = 18_000)]
    net_weight_kg: i32,
    #[schema(example = "540.5")]
    discount_weight_kg: String,
    #[schema(example = "17459.5")]
    final_weight_kg: String,
    #[schema(required = true, example = "17459.5")]
    stock_weight_kg: Option<String>,
    first_weighing_at: DateTime<Utc>,
    second_weighing_at: DateTime<Utc>,
    #[schema(required = true, example = "ABC1D23")]
    tractor_plate: Option<String>,
    trailer_plates: Vec<String>,
    #[schema(required = true)]
    product: Option<TicketProductData>,
    participants: Vec<TicketParticipantData>,
    discounts: Vec<TicketDiscountData>,
    third_party: bool,
    corrected: bool,
    corrections: Vec<TicketCorrectionData>,
    stock_status: StockStatusData,
    #[schema(required = true)]
    stock_movement_id: Option<Uuid>,
    #[schema(required = true, example = "insufficient_stock")]
    stock_rejection: Option<String>,
    /// With `title_has_settlements`: the bill that still has money, for `GET /titles/{id}`; `null` without `title:read`
    #[schema(required = true)]
    stock_rejection_title_id: Option<Uuid>,
    /// The ticket's month (`yyyy-MM`, second weighing in Brasília) while it is closed in the
    /// financeiro. A ticket refused with `period_closed` is posted by itself once it reopens.
    #[schema(required = true, example = "2026-11")]
    closed_month: Option<String>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    /// `true` when a person left the ticket "Sem safra"; absent otherwise. With `harvest_id` null and this absent, the stock picks the harvest
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(required = false)]
    without_harvest: bool,
    /// While `posted`, the harvest the stock used, chosen by a person or picked by it; absent otherwise
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    posted_harvest_id: Option<Uuid>,
    /// `true` while an inbound ticket of grain is `posted` "Sem safra"; absent otherwise. `posted` with neither this nor `posted_harvest_id`: not known, or not grain
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(required = false)]
    posted_without_harvest: bool,
    #[schema(required = true)]
    stock_negative_balance: Option<TicketNegativeBalanceData>,
    /// The impurity of the load, in the company's own stock of the residue product while the ticket is in the stock; absent without one
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    residue: Option<TicketResidueData>,
    /// Why the impurity of the load made no residue; absent otherwise
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    residue_skipped: Option<ResidueSkippedData>,
    #[schema(required = true)]
    do_not_post: Option<TicketDoNotPostData>,
    #[schema(required = true)]
    alerted_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    scale_removal: Option<ScaleRemovalData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    scale_removals: Option<Vec<ScaleRemovalData>>,
    #[schema(required = true)]
    scale_change: Option<ScaleChangeData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    scale_changes: Option<Vec<ScaleChangeData>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    scale_redos: Option<Vec<ScaleRedoData>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    possible_duplicates: Option<Vec<TicketPossibleDuplicateData>>,
    /// The ticket this one may redo, deleted at the scale, still in the stock and waiting for a person's review: until then this one stays out of the stock, with its month open too. Only in the reads (`GET`), on a ticket refused with `period_closed` or marked "Não lançar"; absent otherwise
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    old_ticket_in_review: Option<OldTicketInReviewData>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
    /// Why and by whom the ticket was removed; absent on a ticket that was not removed
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    removal: Option<TicketRemovalData>,
    /// Only on an inbound ticket with one kind of discount above 0 kg, or with none when its product is corn or soybean: without an `approval` it waits to be checked
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    single_discount: Option<TicketSingleDiscountData>,
    /// Only on a scale ticket of 60.000 kg gross or more: without `checked` it waits for a check
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    weight_check: Option<TicketWeightCheckData>,
    origin: TicketOriginData,
    #[schema(required = true)]
    manual: Option<TicketManualData>,
}

impl TicketData {
    pub fn new(
        ticket: &Ticket,
        labels: &TicketLabels,
        quantity_visible: bool,
        amounts_visible: bool,
        with_history: bool,
        actor: &Actor,
    ) -> Self {
        let manual = ticket.manual();
        let scale = labels.scale(ticket.scale_id()).filter(|_| manual.is_none());
        let aliases = labels.aliases();
        let stock = ticket.stock();
        let posted_harvest = stock
            .posted_harvest()
            .filter(|_| stock.status() == StockStatus::Posted);
        let code = |external_id: &str| manual.is_none().then(|| external_id.to_string());
        Self {
            id: ticket.id(),
            scale_id: manual.is_none().then(|| ticket.scale_id()),
            scale_name: scale.map(|scale| scale.name().to_string()),
            scale_responsible_user_id: scale.map(Scale::responsible_user_id),
            scale_responsible_name: scale
                .and_then(|scale| labels.user_name(scale.responsible_user_id()))
                .map(str::to_string),
            external_id: ticket.external_id().to_string(),
            scale_code: ticket.scale_code().to_string(),
            direction: ticket.direction().into(),
            tare_weight_kg: ticket.tare_weight_kg(),
            gross_weight_kg: ticket.gross_weight_kg(),
            net_weight_kg: ticket.net_weight_kg(),
            discount_weight_kg: ticket.discount_weight_kg().to_string(),
            final_weight_kg: ticket.final_weight_kg().to_string(),
            stock_weight_kg: stock.weight_kg().map(|kg| kg.to_string()),
            first_weighing_at: ticket.first_weighing_at(),
            second_weighing_at: ticket.second_weighing_at(),
            tractor_plate: ticket
                .tractor_plate()
                .map(|plate| plate.as_str().to_string()),
            trailer_plates: ticket
                .trailer_plates()
                .iter()
                .map(|plate: &Plate| plate.as_str().to_string())
                .collect(),
            product: ticket.product().map(|product| {
                let alias = aliases.product(product.alias_id());
                let product_id = alias.and_then(ProductAlias::product_id);
                let linked = product_id.and_then(|id| labels.product(id));
                TicketProductData {
                    name: product.name().map(str::to_string),
                    alias_id: product.alias_id(),
                    external_id: alias.and_then(|alias| code(alias.external_id())),
                    product_id,
                    product_name: product_id
                        .and_then(|id| labels.product_name(id))
                        .map(str::to_string),
                    product_category: linked.map(|linked| linked.category.clone()),
                    product_subcategory: linked.and_then(|linked| linked.subcategory.clone()),
                    product_unit: linked.map(|linked| linked.unit.clone()),
                }
            }),
            participants: ticket
                .participants()
                .iter()
                .map(|participant| {
                    let alias = aliases.participant(participant.alias_id());
                    let partner_id = alias.and_then(ParticipantAlias::partner_id);
                    TicketParticipantData {
                        partner_type: participant.partner_type(),
                        name: participant.name().map(str::to_string),
                        alias_id: participant.alias_id(),
                        external_id: alias.and_then(|alias| code(alias.external_id())),
                        partner_id,
                        partner_name: partner_id
                            .and_then(|id| labels.partner_name(id))
                            .map(str::to_string),
                        own_stock: alias.is_some_and(ParticipantAlias::own_stock),
                    }
                })
                .collect(),
            discounts: ticket
                .discounts()
                .iter()
                .map(|discount| TicketDiscountData {
                    name: discount.name().map(str::to_string),
                    alias_id: discount.alias_id(),
                    external_id: aliases
                        .discount(discount.alias_id())
                        .map(|alias| alias.external_id().to_string()),
                    measured_value: discount.measured_value().map(|value| value.to_string()),
                    discount_percentage: discount
                        .discount_percentage()
                        .map(|value| value.to_string()),
                    weight_kg: discount.weight_kg().to_string(),
                })
                .collect(),
            third_party: ticket.third_party(),
            corrected: ticket.is_corrected(),
            corrections: ticket
                .corrections()
                .iter()
                .map(|correction| TicketCorrectionData {
                    corrected_at: correction.corrected_at(),
                    user_id: correction.user_id(),
                    user_name: correction
                        .user_id()
                        .and_then(|id| labels.user_name(id))
                        .map(str::to_string),
                    reason: correction.reason().to_string(),
                    fields: correction.fields().to_vec(),
                    source: correction.source().into(),
                    changes: correction
                        .changes()
                        .map(|changes| field_changes(changes, labels)),
                    scale_change_id: correction.scale_change_id(),
                })
                .collect(),
            stock_status: stock.status().into(),
            stock_movement_id: stock.movement_id(),
            stock_rejection: stock.rejection().map(str::to_string),
            stock_rejection_title_id: stock
                .rejection_title_id()
                .filter(|_| actor.has("title:read")),
            closed_month: aliases.closed_month(ticket).map(month_text),
            harvest_id: stock.harvest_id(),
            harvest_name: stock
                .harvest_id()
                .and_then(|id| labels.harvest_name(id))
                .map(str::to_string),
            without_harvest: stock.without_harvest(),
            posted_harvest_id: posted_harvest.flatten(),
            posted_without_harvest: posted_harvest == Some(None)
                && ticket.direction() == Direction::Inbound
                && labels.is_grain(ticket),
            stock_negative_balance: stock.negative_balance().map(|balance| {
                TicketNegativeBalanceData {
                    harvest_id: balance.harvest_id(),
                    harvest_name: balance
                        .harvest_id()
                        .and_then(|id| labels.harvest_name(id))
                        .map(str::to_string),
                    quantity_kg: quantity_visible.then(|| balance.kg().to_string()),
                    of: labels
                        .negative_balance_of(ticket)
                        .map(|moved| NegativeBalanceOfData::new(moved, labels)),
                }
            }),
            residue: stock.residue().map(|residue| TicketResidueData {
                weight_kg: residue.kg().to_string(),
                product_id: residue.product_id(),
                product_name: labels
                    .product_name(residue.product_id())
                    .map(str::to_string),
                movement_id: residue.movement_id(),
            }),
            residue_skipped: match stock.residue_answer() {
                Some(ResidueAnswer::Skipped(skipped)) => Some(skipped.into()),
                _ => None,
            },
            do_not_post: stock
                .mark()
                .map(|mark| TicketDoNotPostData::new(ticket, mark, labels, actor)),
            alerted_at: stock.alerted_at(),
            scale_removal: ticket
                .latest_scale_removal()
                .map(|removal| ScaleRemovalData::new(removal, labels, false, amounts_visible)),
            scale_removals: with_history.then(|| {
                ticket
                    .scale_removals()
                    .iter()
                    .map(|removal| ScaleRemovalData::new(removal, labels, true, amounts_visible))
                    .collect()
            }),
            scale_change: ticket
                .latest_scale_change()
                .map(|change| ScaleChangeData::new(ticket, change, labels, amounts_visible)),
            scale_changes: with_history.then(|| {
                ticket
                    .scale_changes()
                    .iter()
                    .map(|change| ScaleChangeData::new(ticket, change, labels, amounts_visible))
                    .collect()
            }),
            scale_redos: None,
            possible_duplicates: None,
            old_ticket_in_review: None,
            created_at: ticket.created_at(),
            deleted_at: ticket.deleted_at(),
            removal: ticket.is_removed().then(|| TicketRemovalData {
                reason: ticket.removal_reason().map(str::to_string),
                user_id: ticket.removed_by_user_id(),
                user_name: ticket
                    .removed_by_user_id()
                    .and_then(|id| labels.user_name(id))
                    .map(str::to_string),
            }),
            single_discount: ticket
                .has_discount_to_check(labels.expects_discounts(ticket))
                .then(|| TicketSingleDiscountData {
                    approval: ticket.single_discount_approval().map(|approval| {
                        TicketSingleDiscountApprovalData {
                            approved_at: approval.at,
                            user_id: approval.user_id,
                            user_name: labels.user_name(approval.user_id).map(str::to_string),
                            reason: approval.reason.clone(),
                        }
                    }),
                }),
            weight_check: ticket.has_heavy_weight().then(|| TicketWeightCheckData {
                checked: ticket.weight_check().map(|check| TicketWeightCheckedData {
                    checked_at: check.at,
                    user_id: check.user_id,
                    user_name: labels.user_name(check.user_id).map(str::to_string),
                }),
            }),
            origin: match manual {
                Some(_) => TicketOriginData::Manual,
                None => TicketOriginData::Scale,
            },
            manual: manual.map(|manual| {
                TicketManualData::new(manual, ticket.version(), labels, with_history)
            }),
        }
    }
}

/// Without `ticket:read`, the answer to a write leaves out what the 201 of `POST /tickets` lists
#[derive(Debug, Serialize, ToSchema)]
pub struct TicketBody {
    data: TicketData,
}

impl TicketBody {
    fn with_possible_duplicates(mut self, ticket: &Ticket, found: &[PossibleDuplicate]) -> Self {
        self.data.possible_duplicates = Some(TicketPossibleDuplicateData::of(ticket.id(), found));
        self
    }

    fn with_old_in_review(mut self, ticket: &Ticket, held: &[HeldTicket]) -> Self {
        self.data.old_ticket_in_review = OldTicketInReviewData::of(ticket.id(), held);
        self
    }

    fn with_redos(mut self, ticket: &Ticket, redos: &[RedoView], labels: &TicketLabels) -> Self {
        self.data.scale_redos = Some(
            redos
                .iter()
                .map(|view| ScaleRedoData::new(ticket.id(), view, labels))
                .collect(),
        );
        self
    }

    pub(super) fn new(ticket: &Ticket, labels: &TicketLabels, actor: &Actor) -> Self {
        let reads = actor.has("ticket:read");
        let built = |labels: &TicketLabels| {
            TicketData::new(
                ticket,
                labels,
                sees_balance_quantity(actor),
                sees_title_amounts(actor),
                reads,
                actor,
            )
        };
        if reads {
            return Self {
                data: built(labels),
            };
        }
        let mut data = built(&labels.without_names());
        data.corrections.clear();
        data.do_not_post = None;
        data.scale_change = None;
        data.scale_removal = None;
        data.single_discount = None;
        data.weight_check = None;
        for participant in &mut data.participants {
            participant.name = None;
        }
        Self { data }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketListBody {
    data: Vec<TicketData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TicketListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    scale_id: Option<Uuid>,
    #[param(example = "2026-10-07T00:00:00-03:00")]
    from: Option<DateTime<Utc>>,
    #[param(example = "2026-10-14T23:59:59-03:00")]
    to: Option<DateTime<Utc>>,
    #[param(example = "48213")]
    scale_code: Option<String>,
    #[param(example = "inbound")]
    direction: Option<String>,
    third_party: Option<bool>,
    corrected: Option<bool>,
    #[param(example = "awaiting_links")]
    stock_status: Option<String>,
    product_alias_id: Option<Uuid>,
    participant_alias_id: Option<Uuid>,
    product_id: Option<Uuid>,
    partner_id: Option<Uuid>,
    #[param(example = "producer")]
    partner_type: Option<String>,
    #[param(example = "ABC1D23")]
    search: Option<String>,
    negative_balance: Option<bool>,
    removed_at_scale: Option<bool>,
    #[param(example = "removal")]
    scale_review: Option<String>,
    scale_kept: Option<bool>,
    scale_redo_target: Option<bool>,
    #[param(example = "manual")]
    origin: Option<String>,
    possible_duplicate: Option<bool>,
    #[param(example = "waiting")]
    manual_approval: Option<String>,
    awaiting_month: Option<bool>,
    do_not_post: Option<bool>,
    /// `true`: only the tickets with one kind of discount, or none, that nobody approved yet
    single_discount_waiting: Option<bool>,
    /// `true`: only the scale tickets of 60.000 kg gross or more that nobody checked yet
    weight_check_waiting: Option<bool>,
    /// `true`: only the removed tickets; otherwise they are left out
    removed: Option<bool>,
}

const CATCH_UP_HEADER: &str = "x-scale-catch-up";
const RETRY_AFTER: &str = "300";

pub enum RegisterError {
    CatchUpHeader,
    UseCase(UseCaseError),
}

impl IntoResponse for RegisterError {
    fn into_response(self) -> Response {
        match self {
            RegisterError::CatchUpHeader => error_response(
                StatusCode::BAD_REQUEST,
                "bad_request",
                "Requisição inválida.",
            ),
            RegisterError::UseCase(UseCaseError::Conflict {
                code: "ticket_in_stock",
                message,
            }) => {
                let mut response = UseCaseError::Conflict {
                    code: "ticket_in_stock",
                    message,
                }
                .into_response();
                response
                    .headers_mut()
                    .insert(header::RETRY_AFTER, HeaderValue::from_static(RETRY_AFTER));
                response
            }
            RegisterError::UseCase(error) => error.into_response(),
        }
    }
}

fn catch_up_id(actor: &Actor, headers: &HeaderMap) -> Result<Option<String>, RegisterError> {
    if !matches!(actor.caller().kind(), CallerKind::Integration(_)) {
        return Ok(None);
    }
    let Some(value) = headers.get(CATCH_UP_HEADER) else {
        return Ok(None);
    };
    value
        .to_str()
        .ok()
        .filter(|value| valid_catch_up_id(value))
        .map(|value| Some(value.to_string()))
        .ok_or(RegisterError::CatchUpHeader)
}

#[utoipa::path(
    post,
    path = "/tickets",
    operation_id = "weighing_ticket_register",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("X-Scale-Catch-Up" = Option<String>, Header, description = "Integration keys only (ignored for a user's session): marks the send as part of the scale app's catch-up on old tickets, so a ticket this request puts in `awaiting_links` is announced in a summary instead of one message. 1 to 64 characters of letters, digits, and hyphens (the app sends a lowercase hyphenated UUID); any other value answers 400 `bad_request` and saves nothing. Never stored, never in the audit, never in the answer")
    ),
    request_body(
        content = RegisterTicketBody,
        description = "A finished ticket, as the scale automation sends it. `changed_at_scale_at` is optional: the time of the scale log's mark that announced a change, kept on the change it opens. Only `scale_id`, `external_id`, `scale_code`, `direction`, the two weights (whole kilograms), and the two weighing times (ISO 8601 with offset) are required. A plate keeps only its letters and digits, and one left empty is ignored. A product, participant, or discount without a code is ignored; one with a code and no name keeps its code, with `name` `null`. `third_party` absent is `false`. `event_id` is optional: the scale's unique id of this send (up to 200 characters, trimmed, no control characters), the same on every retry of the send and a new one for each new send; without it, a resend is told from a change by its content. Decimals (`measured_value`, `discount_percentage`, and a discount's `weight_kg`) may be numbers or strings; a discount's `weight_kg` has up to 3 decimal places (grams), sent exactly as the scale computed it"
    ),
    responses(
        (status = 201, description = "The ticket, created; its codes became aliases of the scale, and it went to the stock (`requested`), waits for links (`awaiting_links`), or never goes (`skipped`). Without `ticket:read`, as the scale's key, this answer and the 200 have no name of the scale, a participant, the linked product or a person, nor who answers for the scale or the linked product's category, subcategory and unit; the list of corrections of a corrected ticket is empty, and no mark, decision, or change or deletion at the scale is shown", body = TicketBody),
        (status = 200, description = "The scale already sent this ticket. The ticket as it is now, unchanged, with an `event_id` already applied and the same data; with a new `event_id` and the data the scale sent last or the ticket's current data; or without `event_id` and the data as first sent, as last sent, or as it is now after a correction. With other data, the ticket updated with them, with a correction without a user (\"Corrigido pela balança\"), and checked for the stock again", body = TicketBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:create`, or, for a person, `manual_ticket:manage` too, because a ticket sent here never waits for approval (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such scale in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was removed (`ticket_conflict`); a resend that changes a field that moves the stock while the ticket is `requested`, `posted`, or `reversal_requested`, or once it was posted or corrected by hand (`ticket_in_stock`, with `Retry-After: 300`: the fields that do not move the stock are applied at once and the others wait in the ticket's `scale_change` for the system or a person); an `event_id` the scale already applied, sent with other data (`event_id_reused`); or a write at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`, such as `discounts.0.weight_kg` for a discount weight that is negative or has more than 3 decimal places, or `event_id` blank, with a control character, or above 200 characters), also on a resend, which then changes nothing", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): WeighingState,
    actor: Actor,
    headers: HeaderMap,
    ApiJson(body): ApiJson<RegisterTicketBody>,
) -> Result<(StatusCode, Json<TicketBody>), RegisterError> {
    let catch_up_id = catch_up_id(&actor, &headers)?;
    let response = usecases
        .register_ticket
        .handle(
            &actor,
            RegisterTicketRequest {
                scale_id: body.scale_id,
                external_id: body.external_id,
                scale_code: body.scale_code,
                direction: body.direction,
                tare_weight_kg: body.tare_weight_kg,
                gross_weight_kg: body.gross_weight_kg,
                first_weighing_at: body.first_weighing_at,
                second_weighing_at: body.second_weighing_at,
                tractor_plate: body.tractor_plate,
                trailer_plates: body.trailer_plates.unwrap_or_default(),
                product: body.product.map(|product| ImportedCodeRequest {
                    external_id: product.external_id.unwrap_or_default(),
                    name: product.name.unwrap_or_default(),
                }),
                participants: body
                    .participants
                    .unwrap_or_default()
                    .into_iter()
                    .map(|participant| ImportedParticipantRequest {
                        partner_type: participant.partner_type,
                        external_id: participant.external_id.unwrap_or_default(),
                        name: participant.name.unwrap_or_default(),
                    })
                    .collect(),
                discounts: body
                    .discounts
                    .unwrap_or_default()
                    .into_iter()
                    .map(|discount| ImportedDiscountRequest {
                        external_id: discount.external_id.unwrap_or_default(),
                        name: discount.name.unwrap_or_default(),
                        measured_value: discount.measured_value,
                        discount_percentage: discount.discount_percentage,
                        weight_kg: discount.weight_kg,
                    })
                    .collect(),
                third_party: body.third_party.unwrap_or(false),
                event_id: body.event_id,
                catch_up_id,
                changed_at_scale_at: body.changed_at_scale_at,
            },
        )
        .await
        .map_err(RegisterError::UseCase)?;
    let status = if response.created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((
        status,
        Json(TicketBody::new(&response.data, &response.labels, &actor)),
    ))
}

#[utoipa::path(
    get,
    path = "/tickets",
    operation_id = "weighing_ticket_list",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(TicketListQuery),
    responses(
        (status = 200, description = "The company's tickets not removed, latest second weighing first. `from` and `to` bound `second_weighing_at`, both included (URL-encode the `+` of an offset). `scale_code` matches the whole code. `product_id` keeps the tickets whose product code is linked to that product; `partner_id` those where any participant's code is linked to that partner, only in the role `partner_type` when given. `search` matches part of the ticket code, the scale's ticket id, a plate, or a participant's or product's name (without accents or capitals). `negative_balance=true` keeps the tickets whose posting left the producer's grain balance below zero. `possible_duplicate=true` keeps the tickets waiting for a person because one of the same load is marked \"Não lançar\", or is in the stock and one of the two was typed by hand. `awaiting_month=true` keeps the tickets refused because their month is closed. `do_not_post=true` keeps the tickets marked \"Não lançar\". `false` in any of these four keeps the others. `stock_negative_balance.quantity_kg` is `null` unless the caller is an owner or has `stock_balance:read`. `do_not_post` is the mark \"Não lançar\"; its `exit` is the exit that covers the ticket, absent when no longer found, its partner and quantities `null` without `movement:read` (`Exit`) or `ticket:read` (manual ticket)", body = TicketListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, filter value, period, or `partner_type` without `partner_id` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): WeighingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<TicketListQuery>,
) -> Result<Json<TicketListBody>, UseCaseError> {
    let response = usecases
        .list_tickets
        .handle(
            &actor,
            ListTicketsRequest {
                page: query.page,
                per_page: query.per_page,
                scale_id: query.scale_id,
                from: query.from,
                to: query.to,
                scale_code: query.scale_code,
                direction: query.direction,
                third_party: query.third_party,
                corrected: query.corrected,
                stock_status: query.stock_status,
                product_alias_id: query.product_alias_id,
                participant_alias_id: query.participant_alias_id,
                product_id: query.product_id,
                partner_id: query.partner_id,
                partner_type: query.partner_type,
                search: query.search,
                negative_balance: query.negative_balance,
                removed_at_scale: query.removed_at_scale,
                scale_review: query.scale_review,
                scale_kept: query.scale_kept,
                scale_redo_target: query.scale_redo_target,
                origin: query.origin,
                possible_duplicate: query.possible_duplicate,
                manual_approval: query.manual_approval,
                awaiting_month: query.awaiting_month,
                do_not_post: query.do_not_post,
                single_discount_waiting: query.single_discount_waiting,
                weight_check_waiting: query.weight_check_waiting,
                removed: query.removed,
            },
        )
        .await?;
    let quantity_visible = sees_balance_quantity(&actor);
    let amounts_visible = sees_title_amounts(&actor);
    Ok(Json(TicketListBody {
        data: response
            .data
            .iter()
            .map(|ticket| {
                let mut data = TicketData::new(
                    ticket,
                    &response.labels,
                    quantity_visible,
                    amounts_visible,
                    false,
                    &actor,
                );
                data.scale_redos = Some(
                    response
                        .redos
                        .iter()
                        .filter(|view| view.ticket_id == ticket.id())
                        .map(|view| ScaleRedoData::new(ticket.id(), view, &response.labels))
                        .collect(),
                );
                data.possible_duplicates = Some(TicketPossibleDuplicateData::of(
                    ticket.id(),
                    &response.possible_duplicates,
                ));
                data.old_ticket_in_review = OldTicketInReviewData::of(ticket.id(), &response.held);
                data
            })
            .collect(),
        meta: response.meta,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BalanceHarvestData {
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RefusedTicketData {
    ticket: TicketData,
    #[schema(required = true, example = "10000")]
    balance_kg: Option<String>,
    #[schema(required = true, example = "-7460")]
    balance_after_kg: Option<String>,
    #[schema(required = true)]
    balance_harvests: Option<Vec<BalanceHarvestData>>,
    can_repost: bool,
    #[schema(required = true, example = "insufficient_stock")]
    repost_blocker: Option<&'static str>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RefusedTicketListBody {
    data: Vec<RefusedTicketData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RefusedTicketListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/tickets/refused",
    operation_id = "weighing_ticket_refused_list",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(RefusedTicketListQuery),
    responses(
        (status = 200, description = "The tickets the stock refused (`ticket.stock_rejection`) and nobody removed, latest second weighing first (`second_weighing_at`, then `id`), each as in `GET /tickets` without `scale_redos`; the ones that wait for a person before going to the stock (`possible_duplicate`, `awaiting_approval`, `approval_refused`) and the ones whose deletion at the scale was accepted are left out. `ticket.closed_month` is set while the ticket's month is closed: sent again, it waits and is posted by itself once the month reopens. `balance_kg` is what the stock has today of the ticket's product and owner where the ticket would be posted: the harvest chosen for it, sem safra when a person chose so, the harvest of its date for an inbound ticket, and sem safra plus the harvests started by its date for an outbound one. `balance_after_kg` is that balance once only this ticket is posted, by its `final_weight_kg`. `balance_harvests` names where that balance is, in the order an exit takes it: sem safra (both fields `null`), then the oldest harvest; it is empty when the product isn't grain. The three are `null` unless the caller is an owner or has `stock_balance:read`, and while the product or the producer isn't linked, or the stock has nowhere to post the ticket. `can_repost` tells whether posting it now can work; when `false`, `repost_blocker` is why, as a code: `ticket_removed_at_scale` (its deletion at the scale waits for a person), `old_ticket_in_review` (it may redo a ticket deleted at the scale, `ticket.old_ticket_in_review`, which waits for a person), `possible_duplicate` (`ticket.possible_duplicates`), `awaiting_links` (the product or the producer isn't linked), `ticket_not_for_stock` (its product is marked as never going to the stock), `insufficient_stock` (it takes more than a balance that can't go below zero), `application_required` (a farm's own agrochemical or fertilizer without a buyer leaves only by a field application), `product_not_found`, `product_unit_not_kilogram`, `owner_not_found` or `harvest_not_found`. A manual ticket of a closed harvest isn't checked here: `POST /tickets/{id}/repost` refuses it", body = RefusedTicketListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list_refused(
    State(usecases): WeighingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<RefusedTicketListQuery>,
) -> Result<Json<RefusedTicketListBody>, UseCaseError> {
    let response = usecases
        .list_refused_tickets
        .handle(
            &actor,
            ListRefusedTicketsRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    let quantity_visible = sees_balance_quantity(&actor);
    let amounts_visible = sees_title_amounts(&actor);
    Ok(Json(RefusedTicketListBody {
        data: response
            .data
            .iter()
            .map(|refused| {
                let mut ticket = TicketData::new(
                    &refused.ticket,
                    &response.labels,
                    quantity_visible,
                    amounts_visible,
                    false,
                    &actor,
                );
                ticket.possible_duplicates = Some(TicketPossibleDuplicateData::of(
                    refused.ticket.id(),
                    &response.possible_duplicates,
                ));
                ticket.old_ticket_in_review =
                    OldTicketInReviewData::of(refused.ticket.id(), &response.held);
                let balance = refused.balance.as_ref();
                RefusedTicketData {
                    ticket,
                    balance_kg: balance.map(|balance| kilograms(balance.today).to_string()),
                    balance_after_kg: balance.map(|balance| kilograms(balance.after).to_string()),
                    balance_harvests: balance.map(|balance| {
                        balance
                            .harvests
                            .iter()
                            .map(|harvest| BalanceHarvestData {
                                harvest_id: harvest.as_ref().map(|harvest| harvest.id),
                                harvest_name: harvest.as_ref().map(|harvest| harvest.name.clone()),
                            })
                            .collect()
                    }),
                    can_repost: refused.repost_blocker.is_none(),
                    repost_blocker: refused.repost_blocker,
                }
            })
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/tickets/{id}",
    operation_id = "weighing_ticket_get",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    responses(
        (status = 200, description = "The ticket with its product, participants, discounts, corrections (oldest first), and stock state, with the names of the scale, its responsible, the linked partners and products, the harvest, and who corrected it (`null` when no longer found). `stock_negative_balance` is set while the ticket is `posted` or `reversal_requested` and its posting left the producer's grain balance below zero: the harvest it landed on (`null`: sem safra) and the balance after the posting (`quantity_kg`, negative, `null` unless the caller is an owner or has `stock_balance:read`), never recomputed. `do_not_post` is the mark \"Não lançar\", `null` without one; its `exit` is the exit that covers the ticket (`code` only for a manual ticket), absent when no longer found, and its partner and quantities are `null` without `movement:read` for a manual `Exit`, or `ticket:read` for a manual ticket", body = TicketBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .get_ticket
        .handle(&actor, GetTicketRequest { id })
        .await?;
    Ok(Json(
        TicketBody::new(&response.data, &response.labels, &actor)
            .with_redos(&response.data, &response.redos, &response.labels)
            .with_possible_duplicates(&response.data, &response.possible_duplicates)
            .with_old_in_review(&response.data, &response.held),
    ))
}

#[utoipa::path(
    patch,
    path = "/tickets/{id}",
    operation_id = "weighing_ticket_update",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body(
        content = UpdateTicketBody,
        description = "A correction: `reason` (3 to 10,000 characters) and only the fields that change. `product`, each role in `participants`, and each discount take an alias id of the ticket's scale (`null` removes the product or the participant); `discounts` is the whole new list, each `weight_kg` with up to 3 decimal places, as a number or a string. `tractor_plate` `null` clears it, except on a manual ticket that has one, where a new plate has at least one digit (`invalid`); `trailer_plates` is the whole new list. A manual ticket takes registry ids instead: `product_id`, `partners` (each role a partner id or `null`; the producer or `own_stock: true`, never both), `source_document` (`null` clears it), at most 5 trailer plates, and `manual_discounts`: the whole new list by percentage, the kilograms worked out by the system, as they are again when the weights change. On any ticket, `weight_confirmed: true` when the gross weight changes to 60.000 kg or more (above 100.000 kg it is refused); on a manual ticket `scale_code`, `third_party`, `product`, `participants`, and `discounts` are `invalid`, and on a scale ticket the manual fields are `invalid`. Any other field answers 400"
    ),
    responses(
        (status = 200, description = "The corrected ticket, with the new correction (without `ticket:read`, not shown). After a change to a field that moves the stock, a ticket marked `third_party` is `skipped`; a `skipped` or `awaiting_links` one goes through the stock check again (it may become `requested`); a `rejected` or `reverted` one keeps its status", body = TicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or not a user: an integration key never corrects a ticket (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed; or an alias that is not of the ticket's scale, or of another role; for a manual ticket, a product or partner not in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data, such as a missing or short `reason`, the gross weight below the tare, the 2nd weighing before the 1st, or discounts above the net weight (`invalid`, with `field`), or a discount weight that is negative or has more than 3 decimal places (`invalid` on `discounts.<index>.weight_kg`); nothing changes (`ticket_unchanged`); a field that moves the stock (the weights, the discounts...) on a ticket in the stock (`ticket_in_stock`); the gross weight changed to 60.000 kg or more without `weight_confirmed` (`weight_confirmation_required`, `field` `gross_weight_kg`), or a product not measured in kilograms (`product_not_in_kilograms`); a manual ticket's date, product or direction changed into a harvest with a closing in force, or a person's repost of a manual ticket in such a harvest (`manual_ticket_harvest_closed`, with `harvest_id`); a ticket that waits for its closed month and may redo one deleted at the scale and still in review (`old_ticket_in_review`); a manual ticket that covers one marked \"Não lançar\" (`exit_covers_ticket`, with `ticket_id` and `scale_code` in `error.details`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateTicketBody>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .update_ticket
        .handle(
            &actor,
            UpdateTicketRequest {
                id,
                reason: body.reason.unwrap_or_default(),
                scale_code: body.scale_code,
                direction: body.direction,
                tare_weight_kg: body.tare_weight_kg,
                gross_weight_kg: body.gross_weight_kg,
                first_weighing_at: body.first_weighing_at,
                second_weighing_at: body.second_weighing_at,
                tractor_plate: body.tractor_plate,
                trailer_plates: body.trailer_plates,
                product: body.product,
                participants: body.participants.unwrap_or_default().choices(),
                discounts: body.discounts.map(|discounts| {
                    discounts
                        .into_iter()
                        .map(|discount| DiscountChoice {
                            alias_id: discount.alias_id,
                            measured_value: discount.measured_value,
                            discount_percentage: discount.discount_percentage,
                            weight_kg: discount.weight_kg,
                        })
                        .collect()
                }),
                third_party: body.third_party,
                product_id: body.product_id,
                partners: body.partners.map(ParticipantChoicesBody::roles),
                own_stock: body.own_stock,
                manual_discounts: body.manual_discounts.map(ManualDiscountsBody::typed),
                source_document: body.source_document,
                weight_confirmed: body.weight_confirmed,
            },
        )
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}

#[utoipa::path(
    delete,
    path = "/tickets/{id}",
    operation_id = "weighing_ticket_remove",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body = RemoveTicketBody,
    responses(
        (status = 200, description = "The ticket, removed, with who removed it and why (`removal`); its `external_id` stays taken in the scale", body = TicketBody),
        (status = 400, description = "Malformed id or body (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "No reason, or one under 3 characters or over the technical ceiling of 10.000 (`invalid` on `reason`); the ticket is in the stock: `requested`, `posted`, or `reversal_requested` (`ticket_in_stock`); a manual ticket that covers one marked \"Não lançar\" (`exit_covers_ticket`, with `ticket_id` and `scale_code` in `error.details`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<RemoveTicketBody>>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let reason = body.map(|ApiJson(body)| body.reason).unwrap_or_default();
    let response = usecases
        .remove_ticket
        .handle(&actor, RemoveTicketRequest { id, reason })
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/purge",
    operation_id = "weighing_ticket_purge",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    responses(
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 422, description = "Always, for everyone: no ticket is deleted for good by a person (`ticket_never_purged`); remove it instead", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(_actor: Actor, ApiPath(_id): ApiPath<Uuid>) -> UseCaseError {
    refuse_purge().into()
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/repost",
    operation_id = "weighing_ticket_repost",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body(
        content = RepostTicketBody,
        description = "`harvest_id`: a harvest of the company for the ticket's stock, or `null` to let the stock pick it by the ticket's date; absent keeps the ticket's choice. Send `{}` to keep it. `post_anyway`: `true` posts a ticket the comparison holds (`possible_duplicate`), after a person saw the warning"
    ),
    responses(
        (status = 200, description = "The ticket sent through the stock check again, its refusal cleared: `requested` (the stock is asked again), `awaiting_links`, or `skipped`; or `rejected` with `possible_duplicate` when a ticket of the same load was marked \"Não lançar\", or one typed by hand (or of the scale, for a manual ticket) went to the stock, at that moment; or `rejected` with `awaiting_approval`, and it stays waiting, when nobody approved the manual ticket as it goes now (corrected since, or sent to another harvest)", body = TicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or `post_anyway` by an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed; or no such harvest in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The ticket is not `rejected` or `reverted` (`ticket_not_repostable`); a manual ticket waits for approval (`manual_ticket_awaiting_approval`) or was refused in it (`manual_ticket_refused`); a manual ticket's date, product or direction changed into a harvest with a closing in force, or a person's repost of a manual ticket in such a harvest (`manual_ticket_harvest_closed`, with `harvest_id`); a ticket refused because its month is closed that may redo one deleted at the scale, still in the stock and not reviewed yet (`old_ticket_in_review`, naming the old one); a ticket of the same load (tractor plate, direction and Brasília day of the second weighing) is marked \"Não lançar\", or is in the stock and one of the two was typed by hand, and `post_anyway` didn't come (`possible_duplicate`, naming it); a `reason` missing or invalid (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn repost(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RepostTicketBody>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .repost_ticket
        .handle(
            &actor,
            RepostTicketRequest {
                id,
                harvest_id: body.harvest_id,
                post_anyway: body.post_anyway,
                reason: body.reason,
            },
        )
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}

#[utoipa::path(
    get,
    path = "/tickets/{id}/covering-exits",
    operation_id = "weighing_ticket_covering_exit_list",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    responses(
        (status = 200, description = "The exits typed by hand that can cover the ticket (a manual `Exit` of the stock or a `posted` manual ticket, not reversed, same product, company's own stock) and still have something left, nearest date first. `free_kg` is what the exit has left, `difference_kg` the ticket's weight minus it, `covers` the tickets it already covers. With `moved_from_ticket_id`, listed first, the exit covers a ticket of the same load deleted at the scale, whose weight counts as free: send that id in the mark to move the exit. It also answers for a ticket still in the stock. The partner and the quantities of a manual `Exit` are `null` without `movement:read`", body = CoveringExitListBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update` or `ticket:read`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 422, description = "It isn't an own-stock exit of the scale with its product linked, or it is already marked (`ticket_not_markable`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn covering_exits(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<CoveringExitListBody>, UseCaseError> {
    let response = usecases
        .list_covering_exits
        .handle(&actor, ListCoveringExitsRequest { id })
        .await?;
    let kg = |grams: i64| kilograms(grams).to_string();
    let data = response
        .data
        .into_iter()
        .map(|option| {
            let visible = sees_exit(&actor, option.exit.kind);
            let partner_id = option.exit.partner_id.filter(|_| visible);
            CoveringExitData {
                covered_by: option.exit.kind.into(),
                covered_by_id: option.exit.id,
                code: option.exit.code,
                occurred_at: option.exit.occurred_at,
                partner_id,
                partner_name: partner_id.and_then(|id| response.partners.get(&id).cloned()),
                quantity_kg: visible.then(|| kg(option.exit.quantity_grams)),
                free_kg: visible.then(|| kg(option.free_grams)),
                difference_kg: visible.then(|| kg(option.difference_grams)),
                covers: option
                    .exit
                    .covers
                    .into_iter()
                    .map(|covered| CoveredTicketData {
                        ticket_id: covered.ticket_id,
                        scale_code: covered.scale_code,
                        weight_kg: kg(covered.weight_grams),
                        removed_at_scale: covered.removed_at_scale,
                    })
                    .collect(),
                moved_from_ticket_id: option.moved_from,
            }
        })
        .collect();
    Ok(Json(CoveringExitListBody {
        data,
        has_more: response.has_more,
    }))
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/do-not-post",
    operation_id = "weighing_ticket_do_not_post",
    tag = "weighing",
    description = "The exit is the person's choice: an assistant shows the candidates and asks, even when there is only one, and never picks it.",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body(
        content = MarkDoNotPostBody,
        description = "`covered_by` and `covered_by_id`: the exit typed by hand this load left in, one of `covering-exits`. `reason`: required, at least 3 characters, technical ceiling of 10.000. `confirmed_difference_kg`: the `difference_kg` of the exit in `covering-exits`, as the person saw it (a number or a string), not sent when it is zero. `moved_from_ticket_id`: the ticket of the same load deleted at the scale whose exit moves to this one"
    ),
    responses(
        (status = 200, description = "The ticket marked \"Não lançar\": `skipped`, with `do_not_post`. It never goes to the stock while marked, and the exit can't be reversed", body = TicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed, this one or `moved_from_ticket_id` (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time, or the one its exit comes from (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid `reason` (`invalid`, with `field`); the ticket is in the stock (`ticket_in_stock`) or can't be marked (`ticket_not_markable`); no exit chosen, or it can't cover this ticket (`covering_exit_required`); the exit has nothing left (`covering_exit_used`); the difference now isn't `confirmed_difference_kg`, with the one of now in the message and in `details`, path `confirmed_difference_kg`, as a plain number (`covering_exit_difference`); the exit of `moved_from_ticket_id` can't move, because that ticket still exists at the scale or isn't of the same load (`exit_not_movable`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn mark_do_not_post(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<MarkDoNotPostBody>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .mark_do_not_post
        .handle(
            &actor,
            MarkDoNotPostRequest {
                id,
                exit: body
                    .covered_by
                    .map(CoveringExitKind::from)
                    .zip(body.covered_by_id),
                reason: body.reason.unwrap_or_default(),
                confirmed_difference_kg: body.confirmed_difference_kg,
                moved_from: body.moved_from_ticket_id,
            },
        )
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/do-not-post/undo",
    operation_id = "weighing_ticket_do_not_post_undo",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body(content = UndoDoNotPostBody, description = "`reason`: required, at least 3 characters, technical ceiling of 10.000"),
    responses(
        (status = 200, description = "The ticket without the mark, sent through the stock check at once: `requested`, `awaiting_links`, or `rejected` with `possible_duplicate`; one deleted at the scale goes nowhere until it returns (`awaiting_links`)", body = TicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid `reason` (`invalid`, with `field`), the ticket isn't marked (`ticket_not_marked`), or it may redo one deleted at the scale, still in the stock and not reviewed yet (`old_ticket_in_review`, naming the old one)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn undo_do_not_post(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UndoDoNotPostBody>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .undo_do_not_post
        .handle(
            &actor,
            UndoDoNotPostRequest {
                id,
                reason: body.reason.unwrap_or_default(),
            },
        )
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/single-discount/approve",
    operation_id = "weighing_ticket_single_discount_approve",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body(content = ApproveSingleDiscountBody, description = "`reason`: the description, required, at least 3 characters, technical ceiling of 10.000"),
    responses(
        (status = 200, description = "The ticket with who approved its single discount, when and why; the stock does not change. A later change to the weight of a discount clears the approval", body = TicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid `reason` (`invalid`, with `field`), or nothing to approve (`single_discount_not_waiting`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn approve_single_discount(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ApproveSingleDiscountBody>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .approve_single_discount
        .handle(
            &actor,
            ApproveSingleDiscountRequest {
                id,
                reason: body.reason.unwrap_or_default(),
            },
        )
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/weight-check",
    operation_id = "weighing_ticket_weight_check",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body(content = CheckTicketWeightBody, description = "`gross_weight_kg`: the gross weight the person saw and says is right"),
    responses(
        (status = 200, description = "The ticket with its gross weight checked; the stock does not change. A new gross weight of 60.000 kg or more waits again", body = TicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The gross weight is another now (`weight_changed`), or nothing to check (`weight_check_not_waiting`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn check_weight(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<CheckTicketWeightBody>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .check_weight
        .handle(
            &actor,
            CheckWeightRequest {
                id,
                gross_weight_kg: body.gross_weight_kg,
            },
        )
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WithoutHarvestBody {
    #[schema(min_items = 1, max_items = 100)]
    ticket_ids: Vec<Uuid>,
    without_harvest: bool,
}

#[derive(Serialize, ToSchema)]
pub struct TicketChoiceData {
    ticket_id: Uuid,
    #[schema(required = true)]
    scale_code: Option<String>,
    ok: bool,
    #[schema(required = true, example = "ticket_in_stock")]
    code: Option<String>,
    #[schema(required = true)]
    message: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct TicketChoicesBody {
    data: Vec<TicketChoiceData>,
}

#[utoipa::path(
    post,
    path = "/tickets/without-harvest",
    operation_id = "weighing_ticket_without_harvest",
    tag = "weighing",
    security(("session" = [])),
    request_body(content = WithoutHarvestBody, description = "Up to 100 tickets. `without_harvest`: `true` leaves them \"Sem safra\", `false` lets the stock pick again"),
    responses(
        (status = 200, description = "One result per ticket, in the order sent. A ticket with `ok` false was not changed: `ticket_in_stock`, `ticket_removed_at_scale`, `manual_ticket_harvest_closed`, `conflict` or `not_found`; `internal`: not confirmed, an error stopped the batch", body = TicketChoicesBody),
        (status = 400, description = "Malformed request (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 409, description = "A write at the same time (`conflict`). A ticket changed meanwhile doesn't refuse the request: it answers `conflict` in its own `code`", body = ErrorBody),
        (status = 422, description = "No ticket or more than 100 (`invalid`), or not available yet (`without_harvest_unavailable`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn choose_without_harvest(
    State(usecases): WeighingState,
    actor: Actor,
    ApiJson(body): ApiJson<WithoutHarvestBody>,
) -> Result<Json<TicketChoicesBody>, UseCaseError> {
    let choices = usecases
        .choose_without_harvest
        .handle(
            &actor,
            ChooseWithoutHarvestRequest {
                ticket_ids: body.ticket_ids,
                without_harvest: body.without_harvest,
            },
        )
        .await?;
    Ok(Json(TicketChoicesBody {
        data: choices
            .into_iter()
            .map(|choice| {
                let (code, message) = choice
                    .refusal
                    .map(|refusal| (refusal.code.to_string(), refusal.message))
                    .unzip();
                TicketChoiceData {
                    ticket_id: choice.ticket_id,
                    scale_code: choice.scale_code,
                    ok: code.is_none(),
                    code,
                    message,
                }
            })
            .collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/revert",
    operation_id = "weighing_ticket_revert",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body(content = RevertTicketBody, description = "`reason`: why the posting is undone, required, at least 3 characters, technical ceiling of 10.000. Show the person `GET /tickets/{id}/links` first"),
    responses(
        (status = 200, description = "The ticket, `reversal_requested`: the stock is asked to reverse its movement on the movement's own date, and answers by making it `reverted` or back `posted` with the refusal in `stock_rejection` (`period_closed` while that month is closed)", body = TicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update` (`forbidden`); or the ticket to undo is linked to a nota, a contract or a bill, and the caller has no `linked_ticket:manage` or is an assistant connection (`forbidden`, its `message` says who may)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`reason` missing or invalid (`invalid`, field `reason`); the ticket is not `posted` (`ticket_not_posted`), or it is deleted at the scale and not kept (`ticket_removed_at_scale`): use `POST /tickets/{id}/scale-removal/revert`; a manual ticket that covers one marked \"Não lançar\" (`exit_covers_ticket`, with `ticket_id` and `scale_code` in `error.details`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "What is linked to the ticket could not be read and nothing was undone: try again (`links_unavailable`)", body = ErrorBody),
    )
)]
pub async fn revert(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<RevertTicketBody>>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let reason = body
        .and_then(|ApiJson(body)| body.reason)
        .unwrap_or_default();
    let response = usecases
        .revert_ticket
        .handle(&actor, RevertTicketRequest { id, reason })
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketLinkListBody {
    data: Vec<TicketLinkData>,
    /// Why the caller may not undo the posting, to show as it is; `null` when they may, or when
    /// nothing is `posted`
    #[schema(required = true)]
    undo_refused: Option<&'static str>,
}

#[utoipa::path(
    get,
    path = "/tickets/{id}/links",
    operation_id = "weighing_ticket_link_list",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    responses(
        (status = 200, description = "What is linked to the ticket now: its NF-e, the received note tied to it, its sale or withdrawal, contract, freight and bills, to show before its posting is undone, and in `undo_refused` why the caller may not undo it. `title_amount_cents` and `title_settled_cents` are `null`, and `title_advance_cents` absent, without `title:read`, and the received note's `reference` (its number) without `invoice:read`", body = TicketLinkListBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn links(
    State(usecase): State<Arc<ListTicketLinksUseCase>>,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TicketLinkListBody>, UseCaseError> {
    let response = usecase
        .handle(&actor, ListTicketLinksRequest { id })
        .await?;
    let amounts_visible = sees_title_amounts(&actor);
    Ok(Json(TicketLinkListBody {
        data: response
            .data
            .iter()
            .map(|link| {
                if amounts_visible {
                    TicketLinkData::new(link)
                } else {
                    TicketLinkData::new(&link.without_amounts())
                }
            })
            .collect(),
        undo_refused: response.undo_refused,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PresenceBody {
    #[schema(example = false)]
    present: Option<bool>,
    #[schema(example = "2026-10-29T14:20:05-03:00")]
    observed_at: Option<String>,
    #[serde(default)]
    #[schema(example = "2026-10-29T14:18:40-03:00")]
    removed_at_scale_at: Option<String>,
    #[serde(default)]
    backlog: Option<bool>,
    #[serde(default)]
    #[schema(example = "log")]
    source: Option<String>,
}

#[utoipa::path(
    put,
    path = "/scales/{scale_id}/tickets/{external_id}/presence",
    operation_id = "weighing_ticket_report_presence",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("scale_id" = Uuid, Path, description = "The scale's id"),
        ("external_id" = String, Path, description = "The scale's ticket id, as sent in `POST /tickets`, percent-encoded as one path segment (`/`, `%`, `.` and spaces too). It is decoded once; 1 to 200 characters, no control character")
    ),
    request_body(
        content = PresenceBody,
        description = "What the scale automation saw. `present` and `observed_at` (ISO 8601 with an offset, by the scale PC's clock) are required. `removed_at_scale_at` (ISO 8601 with an offset) is optional and only with `present: false`. `source` (optional: `log`, `absence` or `reconciliation`) tells how the app found it; `reconciliation` gives the episode the origin `reconciliation`, anything else `app_report`. `backlog: true` marks a notice of the app's first reconciliation (it goes to review). Reports are ordered by `observed_at`: one not after the last accepted report changes nothing. A report up to 5 minutes ahead of the server is clamped to the server's clock; more is `clock_skew`; before the ticket's arrival minus 5 minutes is `invalid`"
    ),
    responses(
        (status = 204, description = "Accepted, including a repeat and a report that changed nothing. A `present: false` opens a deletion episode (at most one not returned per ticket): to review (`in_review`) with its reasons (`auto_off`, `backlog`); a `present: true` closes it (`returned`), except when the system had reversed the ticket before the automatic reversal ended: it stays in review for a person, still out of the stock. Nothing else of the ticket changes"),
        (status = 400, description = "Malformed request or path (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:create`, or, for a person, `manual_ticket:manage` too, because the report decides what enters the stock (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The scale does not exist, belongs to another company, or was removed: one identical answer for the three (`not_found`); or no ticket with that `external_id` in the scale (`scale_ticket_not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was removed in the system (`ticket_conflict`), or a write at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`external_id` in the path, `present`, `observed_at` (no offset, year 0001 or 9999, or before the ticket's arrival minus 5 minutes) or `removed_at_scale_at` invalid (`invalid`, with `field`); or `observed_at` more than 5 minutes ahead of the server (`clock_skew`)", body = ErrorBody),
        (status = 429, description = "More than 60 reports a minute for the key (`too_many_requests`, with `Retry-After`), or a 6th episode for the ticket in 24 hours (`scale_removal_limit`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn report_presence(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath((scale_id, external_id)): ApiPath<(Uuid, String)>,
    ApiJson(body): ApiJson<PresenceBody>,
) -> Result<Response, UseCaseError> {
    let response = usecases
        .report_presence
        .handle(
            &actor,
            ReportScalePresenceRequest {
                scale_id,
                external_id,
                present: body.present,
                observed_at: body.observed_at,
                removed_at_scale_at: body.removed_at_scale_at,
                backlog: body.backlog.unwrap_or(false),
                source: body.source,
            },
        )
        .await?;
    Ok(match response.answer {
        PresenceAnswer::Accepted => StatusCode::NO_CONTENT.into_response(),
        PresenceAnswer::TicketNotFound => error_response(
            StatusCode::NOT_FOUND,
            "scale_ticket_not_found",
            "Este ticket da balança não está no sistema.",
        ),
    })
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ScaleRemovalReasonBody {
    #[schema(example = "duplicate")]
    reason: Option<String>,
    #[schema(example = "Pesagem de calibração da balança")]
    note: Option<String>,
    redo_ticket_id: Option<Uuid>,
}

#[utoipa::path(
    put,
    path = "/tickets/{id}/scale-removal/reason",
    operation_id = "weighing_ticket_scale_removal_reason_set",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body(
        content = ScaleRemovalReasonBody,
        description = "The deletion reason of the ticket's episode not returned: `reason` is required, one of `duplicate` (Pesagem duplicada), `wrong_producer` (Produtor errado), `wrong_product` (Produto errado), `wrong_weight_redone` (Peso errado, refeito em outro ticket), `truck_cancelled` (Caminhão desistiu ou cancelou), `test` (Teste), `other` (Outro, with `note` of at least 10 characters, technical ceiling of 10.000); `note` only with `other`. `redone` is set only by the system"
    ),
    responses(
        (status = 200, description = "The ticket with its deletion reason set or changed (who and when in `scale_removal`); the same reason again changes nothing. Allowed in every state but `returned`", body = TicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time, or it came back at the scale meanwhile (`conflict`)", body = ErrorBody),
        (status = 422, description = "`reason` or `note` invalid (`invalid`, with `field`); or the ticket has no deletion episode not returned (`scale_removal_not_open`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn set_scale_removal_reason(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ScaleRemovalReasonBody>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .set_scale_removal_reason
        .handle(
            &actor,
            SetScaleRemovalReasonRequest {
                id,
                reason: body.reason,
                note: body.note,
                redo_ticket_id: body.redo_ticket_id,
            },
        )
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ScaleChangeDecisionBody {
    #[schema(example = "Conferi com o ticket de papel")]
    reason: Option<String>,
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/scale-change/apply",
    operation_id = "weighing_ticket_scale_change_apply",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body(
        content = ScaleChangeDecisionBody,
        description = "`reason`: required, at least 3 characters, technical ceiling of 10.000"
    ),
    responses(
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 200, description = "\"Aceitar\": a `posted` ticket is reverted by the user and its change is `reverting` (the server applies the stored `changes` as \"Corrigido pela balança\" and reposts it with its pinned harvest when the stock answers); a ticket out of the stock has the change applied at once and sent to the stock again; the change becomes `applied` and its version becomes the scale's last sent version", body = TicketBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or an integration key (`forbidden`); or the ticket to undo is linked to a nota, a contract or a bill, and the caller has no `linked_ticket:manage` or is an assistant connection (`forbidden`, its `message` says who may)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The ticket has no change in review (`scale_change_not_in_review`); it is `requested` (`ticket_not_posted`); it is \"Excluído na balança\" (`ticket_removed_at_scale`); it waits for its month and may redo a ticket deleted at the scale and not reviewed yet (`old_ticket_in_review`); or `reason` or the stored version is invalid (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "What is linked to the ticket could not be read and nothing was undone: try again (`links_unavailable`)", body = ErrorBody),
    )
)]
pub async fn apply_scale_change(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ScaleChangeDecisionBody>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .apply_scale_change
        .handle(
            &actor,
            DecideScaleChangeRequest {
                id,
                reason: body.reason.unwrap_or_default(),
            },
        )
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/scale-change/decline",
    operation_id = "weighing_ticket_scale_change_decline",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body(
        content = ScaleChangeDecisionBody,
        description = "`reason`: required, at least 3 characters, technical ceiling of 10.000"
    ),
    responses(
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 200, description = "\"Manter como está\": the change is `declined` and the ticket stays as it is; the import answers 200, unchanged, to that version of the scale", body = TicketBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The ticket has no change in review (`scale_change_not_in_review`), or `reason` is invalid (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn decline_scale_change(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ScaleChangeDecisionBody>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .decline_scale_change
        .handle(
            &actor,
            DecideScaleChangeRequest {
                id,
                reason: body.reason.unwrap_or_default(),
            },
        )
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}

#[utoipa::path(
    post,
    path = "/scale-redos/{id}/reject",
    operation_id = "weighing_scale_redo_reject",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The pair's id (`scale_redos[].id`)")),
    responses(
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 200, description = "\"Não é este\" / \"Desfazer ligação\": the pair is `rejected`; answers the old ticket (the one deleted at the scale)", body = TicketBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such pair in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The pair was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The pair is already rejected (`scale_redo_not_open`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reject_scale_redo(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .reject_scale_redo
        .handle(&actor, RejectScaleRedoRequest { id })
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/scale-removal/keep",
    operation_id = "weighing_ticket_scale_removal_keep",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body(
        content = ScaleRemovalReasonBody,
        description = "Optional deletion reason sent with the action (see the reason route); `{}` when the episode already has one"
    ),
    responses(
        (status = 200, description = "\"Manter no sistema\": the episode is `kept` (who and when); the ticket stays as it is (an excluded ticket stays `reverted` for a person to repost)", body = TicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time, or it came back at the scale meanwhile (`conflict`)", body = ErrorBody),
        (status = 422, description = "`reason` or `note` invalid (`invalid`, with `field`); no deletion reason (`scale_removal_reason_required`); or the episode is not `in_review` or `excluded` (`scale_removal_not_in_review`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn keep_scale_removal(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ScaleRemovalReasonBody>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .keep_scale_removal
        .handle(
            &actor,
            KeepScaleRemovalRequest {
                id,
                reason: body.reason,
                note: body.note,
                redo_ticket_id: body.redo_ticket_id,
            },
        )
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/scale-removal/revert",
    operation_id = "weighing_ticket_scale_removal_revert",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body(
        content = ScaleRemovalReasonBody,
        description = "Optional deletion reason sent with the action (see the reason route); `{}` when the episode already has one"
    ),
    responses(
        (status = 200, description = "\"Estornar do estoque\": a `posted` ticket asks the stock to reverse its movement and its episode is `reverting` (`excluded` once the stock answers, back to `in_review` with the reason `insufficient_stock` or `stock_rejected` if it refuses); a ticket not in the stock (`skipped`, `awaiting_links`, `rejected`, `reverted`) is `excluded` at once and never enters the stock while excluded", body = TicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or an integration key (`forbidden`); or the ticket to undo is linked to a nota, a contract or a bill, and the caller has no `linked_ticket:manage` or is an assistant connection (`forbidden`, its `message` says who may)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time, or it came back at the scale meanwhile (`conflict`)", body = ErrorBody),
        (status = 422, description = "`reason` or `note` invalid (`invalid`, with `field`); no deletion reason (`scale_removal_reason_required`); the episode is not `in_review` (`scale_removal_not_in_review`); or the stock has not answered the ticket yet (`ticket_not_posted`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "What is linked to the ticket could not be read and nothing was undone: try again (`links_unavailable`)", body = ErrorBody),
    )
)]
pub async fn revert_scale_removal(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ScaleRemovalReasonBody>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .revert_scale_removal
        .handle(
            &actor,
            RevertScaleRemovalRequest {
                id,
                reason: body.reason,
                note: body.note,
                redo_ticket_id: body.redo_ticket_id,
            },
        )
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ScaleReviewSummaryData {
    #[schema(example = 3)]
    removals: i64,
    #[schema(example = 0)]
    changes: i64,
    #[schema(example = 5)]
    reasons_pending: i64,
    #[schema(example = 1)]
    months_closed: i64,
    #[schema(example = 2)]
    awaiting_links: i64,
    #[schema(example = 1)]
    rejected: i64,
    #[schema(example = 1)]
    possible_duplicates: i64,
    /// Absent without any
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, example = 1)]
    awaiting_approval: Option<i64>,
    #[schema(required = false, example = 2)]
    single_discounts: i64,
    #[schema(required = false)]
    ticket_ids: ScaleReviewTicketIdsData,
    can_decide: bool,
}

/// The tickets behind each count: the last 200 to enter, the newest first
#[derive(Debug, Serialize, ToSchema)]
pub struct ScaleReviewTicketIdsData {
    removals: Vec<Uuid>,
    changes: Vec<Uuid>,
    reasons_pending: Vec<Uuid>,
    months_closed: Vec<Uuid>,
    awaiting_links: Vec<Uuid>,
    rejected: Vec<Uuid>,
    possible_duplicates: Vec<Uuid>,
    awaiting_approval: Vec<Uuid>,
    single_discounts: Vec<Uuid>,
}

impl From<ScaleReviewTicketIds> for ScaleReviewTicketIdsData {
    fn from(ids: ScaleReviewTicketIds) -> Self {
        Self {
            removals: ids.removals,
            changes: ids.changes,
            reasons_pending: ids.reasons_pending,
            months_closed: ids.months_closed,
            awaiting_links: ids.awaiting_links,
            rejected: ids.rejected,
            possible_duplicates: ids.possible_duplicates,
            awaiting_approval: ids.awaiting_approval,
            single_discounts: ids.single_discounts,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ScaleReviewSummaryBody {
    data: ScaleReviewSummaryData,
}

impl ScaleReviewSummaryBody {
    fn new(summary: ScaleReviewSummary, can_decide: bool) -> Self {
        Self {
            data: ScaleReviewSummaryData {
                removals: summary.removals,
                changes: summary.changes,
                reasons_pending: summary.reasons_pending,
                months_closed: summary.months_closed,
                awaiting_links: summary.awaiting_links,
                rejected: summary.rejected,
                possible_duplicates: summary.possible_duplicates,
                awaiting_approval: Some(summary.awaiting_approval).filter(|count| *count > 0),
                single_discounts: summary.single_discounts,
                ticket_ids: summary.ticket_ids.into(),
                can_decide,
            },
        }
    }
}

#[utoipa::path(
    get,
    path = "/scale-reviews/summary",
    operation_id = "weighing_scale_review_summary",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "What waits for a person, each count with its filter in `GET /tickets`: `removals`, deleted at the scale, to review (`scale_review=removal`); `changes`, changed at the scale, to review (`scale_review=change`); `reasons_pending`, deleted without a reason (`scale_review=reason_pending`); `months_closed`, waiting for their month to be reopened in the financeiro (`scale_review=month_closed`); `awaiting_links`, waiting for a link (`stock_status=awaiting_links`); `rejected`, refused by the stock, without the closed months, possible duplicates and manual tickets not approved (`stock_status=rejected&possible_duplicate=false&awaiting_month=false&manual_approval=none`) nor, as in `GET /tickets/refused`, the ones whose deletion at the scale was accepted; `possible_duplicates` (`possible_duplicate=true`); `awaiting_approval` (`manual_approval=waiting`); `single_discounts`, entries with one discount or none to check (`single_discount_waiting=true`). `ticket_ids`: the last 200 of each count. `can_decide`: the caller is a user who can decide them (owner or `ticket:update`)", body = ScaleReviewSummaryBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:read` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn scale_review_summary(
    State(usecases): WeighingState,
    actor: Actor,
) -> Result<Json<ScaleReviewSummaryBody>, UseCaseError> {
    let response = usecases
        .scale_review_summary
        .handle(&actor, ScaleReviewSummaryRequest)
        .await?;
    Ok(Json(ScaleReviewSummaryBody::new(
        response.data,
        response.can_decide,
    )))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_update_body_tells_an_absent_field_from_a_null_one_and_refuses_unknown_fields() {
        let body: UpdateTicketBody = serde_json::from_value(json!({
            "reason": "Produtor errado",
            "tractor_plate": null,
            "participants": { "producer": "0199e3c4-5b1a-7c2d-9e8f-1a2b3c4d5e6f", "carrier": null }
        }))
        .unwrap();

        assert_eq!(body.tractor_plate, Some(None));
        assert_eq!(body.product, None);
        let choices = body.participants.unwrap().choices();
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[1].partner_type, PartnerType::Carrier);
        assert_eq!(choices[1].alias_id, None);
        for unknown in [
            json!({ "reason": "x", "external_id": "1" }),
            json!({ "reason": "x", "stock_status": "posted" }),
            json!({ "reason": "x", "participants": { "owner": null } }),
        ] {
            assert!(serde_json::from_value::<UpdateTicketBody>(unknown).is_err());
        }
    }

    #[test]
    fn a_resend_held_as_a_change_answers_409_with_retry_after_300_and_other_conflicts_without_it() {
        let held = RegisterError::UseCase(UseCaseError::Conflict {
            code: "ticket_in_stock",
            message: "Desfaça o lançamento do ticket no estoque antes de reenviá-lo.".to_string(),
        })
        .into_response();
        let other = RegisterError::UseCase(UseCaseError::Conflict {
            code: "ticket_conflict",
            message: "x".to_string(),
        })
        .into_response();

        assert_eq!(held.status(), StatusCode::CONFLICT);
        assert_eq!(held.headers()[header::RETRY_AFTER], "300");
        assert_eq!(other.status(), StatusCode::CONFLICT);
        assert!(other.headers().get(header::RETRY_AFTER).is_none());
    }

    #[test]
    fn the_register_body_accepts_decimals_as_numbers_or_text_and_blank_lists() {
        let body: RegisterTicketBody = serde_json::from_value(json!({
            "scale_id": "0199e3c4-5b1a-7c2d-9e8f-1a2b3c4d5e6f",
            "external_id": "9001",
            "scale_code": "48213",
            "direction": "inbound",
            "tare_weight_kg": 15000,
            "gross_weight_kg": 33000,
            "first_weighing_at": "2026-10-13T14:20:00-03:00",
            "second_weighing_at": "2026-10-13T14:55:00-03:00",
            "trailer_plates": null,
            "third_party": null,
            "discounts": [
                { "external_id": "1", "name": "Umidade", "measured_value": 18.5, "discount_percentage": "3.125", "weight_kg": 540 }
            ]
        }))
        .unwrap();

        let discounts = body.discounts.unwrap();
        assert_eq!(discounts[0].measured_value.unwrap().to_string(), "18.5");
        assert_eq!(
            discounts[0].discount_percentage.unwrap().to_string(),
            "3.125"
        );
        assert!(body.trailer_plates.is_none());
        assert!(body.third_party.is_none());
    }
}
