use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, error_response};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{WeighingState, present};
use crate::application::usecases::ticket::TicketLabels;
use crate::application::usecases::ticket::get::GetTicketRequest;
use crate::application::usecases::ticket::keep_scale_removal::KeepScaleRemovalRequest;
use crate::application::usecases::ticket::list::ListTicketsRequest;
use crate::application::usecases::ticket::purge::PurgeTicketRequest;
use crate::application::usecases::ticket::register::{
    ImportedCodeRequest, ImportedDiscountRequest, ImportedParticipantRequest, RegisterTicketRequest,
};
use crate::application::usecases::ticket::remove::RemoveTicketRequest;
use crate::application::usecases::ticket::report_presence::{
    PresenceAnswer, ReportScalePresenceRequest,
};
use crate::application::usecases::ticket::repost::RepostTicketRequest;
use crate::application::usecases::ticket::revert::RevertTicketRequest;
use crate::application::usecases::ticket::update::{
    DiscountChoice, ParticipantChoice, UpdateTicketRequest,
};
use crate::enterprise::entities::participant_alias::ParticipantAlias;
use crate::enterprise::entities::product_alias::ProductAlias;
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::entities::scale_removal::{ScaleRemoval, ScaleRemovalStatus};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::plate::Plate;
use crate::enterprise::value_objects::stock_status::StockStatus;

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
    #[schema(example = "Marco")]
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
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RepostTicketBody {
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    harvest_id: Option<Option<Uuid>>,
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
    #[schema(required = true, example = "Marco")]
    name: Option<String>,
    alias_id: Uuid,
    #[schema(required = true, example = "15")]
    external_id: Option<String>,
    #[schema(required = true)]
    partner_id: Option<Uuid>,
    #[schema(required = true, example = "Marco Antonio da Silva")]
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScaleRemovalStatusData {
    Open,
    Kept,
    Returned,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ScaleRemovalData {
    id: Uuid,
    status: ScaleRemovalStatusData,
    detected_at: DateTime<Utc>,
    #[schema(required = true)]
    removed_at_scale_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    kept_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    kept_by_user_id: Option<Uuid>,
    #[schema(required = true, example = "Ana Souza")]
    kept_by_name: Option<String>,
    #[schema(required = true)]
    returned_at: Option<DateTime<Utc>>,
}

impl ScaleRemovalData {
    fn new(removal: &ScaleRemoval, labels: &TicketLabels) -> Self {
        Self {
            id: removal.id(),
            status: match removal.status() {
                Some(ScaleRemovalStatus::Open) => ScaleRemovalStatusData::Open,
                Some(ScaleRemovalStatus::Kept) => ScaleRemovalStatusData::Kept,
                None => ScaleRemovalStatusData::Returned,
            },
            detected_at: removal.detected_at(),
            removed_at_scale_at: removal.removed_at_scale_at(),
            kept_at: removal.kept_at(),
            kept_by_user_id: removal.kept_by_user_id(),
            kept_by_name: removal
                .kept_by_user_id()
                .and_then(|id| labels.user_name(id))
                .map(str::to_string),
            returned_at: removal.returned_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketData {
    id: Uuid,
    scale_id: Uuid,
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
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    #[schema(required = true)]
    alerted_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    scale_removal: Option<ScaleRemovalData>,
    scale_removals: Vec<ScaleRemovalData>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl TicketData {
    pub fn new(ticket: &Ticket, labels: &TicketLabels) -> Self {
        let scale = labels.scale(ticket.scale_id());
        let aliases = labels.aliases();
        let stock = ticket.stock();
        Self {
            id: ticket.id(),
            scale_id: ticket.scale_id(),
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
                    external_id: alias.map(|alias| alias.external_id().to_string()),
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
                        external_id: alias.map(|alias| alias.external_id().to_string()),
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
                })
                .collect(),
            stock_status: stock.status().into(),
            stock_movement_id: stock.movement_id(),
            stock_rejection: stock.rejection().map(str::to_string),
            harvest_id: stock.harvest_id(),
            harvest_name: stock
                .harvest_id()
                .and_then(|id| labels.harvest_name(id))
                .map(str::to_string),
            alerted_at: stock.alerted_at(),
            scale_removal: ticket
                .pending_scale_removal()
                .map(|removal| ScaleRemovalData::new(removal, labels)),
            scale_removals: ticket
                .scale_removals()
                .iter()
                .map(|removal| ScaleRemovalData::new(removal, labels))
                .collect(),
            created_at: ticket.created_at(),
            deleted_at: ticket.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketBody {
    data: TicketData,
}

impl TicketBody {
    fn new(ticket: &Ticket, labels: &TicketLabels) -> Self {
        Self {
            data: TicketData::new(ticket, labels),
        }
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
    removed_at_scale: Option<bool>,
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
}

#[utoipa::path(
    post,
    path = "/tickets",
    operation_id = "weighing_ticket_register",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = RegisterTicketBody,
        description = "A finished ticket, as the scale automation sends it. Only `scale_id`, `external_id`, `scale_code`, `direction`, the two weights (whole kilograms), and the two weighing times (ISO 8601 with offset) are required. A plate keeps only its letters and digits, and one left empty is ignored. A product, participant, or discount without a code is ignored; one with a code and no name keeps its code, with `name` `null`. `third_party` absent is `false`. `event_id` is optional: the scale's unique id of this send (up to 200 characters, trimmed, no control characters), the same on every retry of the send and a new one for each new send; without it, a resend is told from a change by its content. Decimals (`measured_value`, `discount_percentage`, and a discount's `weight_kg`) may be numbers or strings; a discount's `weight_kg` has up to 3 decimal places (grams), sent exactly as the scale computed it"
    ),
    responses(
        (status = 201, description = "The ticket, created; its codes became aliases of the scale, and it went to the stock (`requested`), waits for links (`awaiting_links`), or never goes (`skipped`)", body = TicketBody),
        (status = 200, description = "The scale already sent this ticket: with an `event_id` already applied and the same data, the ticket as it is now, unchanged; with a new `event_id` and the data the scale sent last or the ticket's current data, or without `event_id` and the data as first sent, as last sent, or as it is now after a correction, the ticket as it is now, unchanged; with other data, the ticket updated with them, with a correction without a user (\"Corrigido pela balança\"), and checked for the stock again", body = TicketBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such scale in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was removed (`ticket_conflict`); a resend that changes a field that moves the stock while the ticket is `requested`, `posted`, or `reversal_requested` (`ticket_in_stock`); an `event_id` the scale already applied, sent with other data (`event_id_reused`); or a write at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`, such as `discounts.0.weight_kg` for a discount weight that is negative or has more than 3 decimal places, or `event_id` blank, with a control character, or above 200 characters), also on a resend, which then changes nothing", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): WeighingState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterTicketBody>,
) -> Result<(StatusCode, Json<TicketBody>), UseCaseError> {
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
            },
        )
        .await?;
    let status = if response.created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((
        status,
        Json(TicketBody::new(&response.data, &response.labels)),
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
        (status = 200, description = "The company's tickets not removed, latest second weighing first (`second_weighing_at`, then `id`). `from` and `to` bound `second_weighing_at`, both included (URL-encode the `+` of an offset). `scale_code` matches the whole code. `product_id` keeps the tickets whose product code is linked to that product; `partner_id` those where any participant's code is linked to that partner, only in the role `partner_type` when given. `search` matches part of the ticket code, the scale's ticket id, a plate, or a participant's or product's name (without accents or capitals). `removed_at_scale=true` keeps the tickets with an open alert of deletion at the scale (not kept, not back); `false` the others", body = TicketListBody),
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
                removed_at_scale: query.removed_at_scale,
                stock_status: query.stock_status,
                product_alias_id: query.product_alias_id,
                participant_alias_id: query.participant_alias_id,
                product_id: query.product_id,
                partner_id: query.partner_id,
                partner_type: query.partner_type,
                search: query.search,
            },
        )
        .await?;
    Ok(Json(TicketListBody {
        data: response
            .data
            .iter()
            .map(|ticket| TicketData::new(ticket, &response.labels))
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
        (status = 200, description = "The ticket with its product, participants, discounts, corrections (oldest first), and stock state, with the names of the scale, its responsible, the linked partners and products, the harvest, and who corrected it (`null` when no longer found)", body = TicketBody),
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
    Ok(Json(TicketBody::new(&response.data, &response.labels)))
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
        description = "A correction: `reason` (3 to 500 characters) and only the fields that change. `product`, each role in `participants`, and each discount take an alias id of the ticket's scale (`null` removes the product or the participant); `discounts` is the whole new list, each `weight_kg` with up to 3 decimal places, as a number or a string. `tractor_plate` `null` clears it; `trailer_plates` is the whole new list. Any other field answers 400"
    ),
    responses(
        (status = 200, description = "The corrected ticket, with the new correction. After a change to a field that moves the stock, a ticket marked `third_party` is `skipped`; a `skipped` or `awaiting_links` one goes through the stock check again (it may become `requested`); a `rejected` or `reverted` one keeps its status", body = TicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or not a user: an integration key never corrects a ticket (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed; or an alias that is not of the ticket's scale, or of another role (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data, such as a missing or short `reason`, the gross weight below the tare, the 2nd weighing before the 1st, or discounts above the net weight (`invalid`, with `field`), or a discount weight that is negative or has more than 3 decimal places (`invalid` on `discounts.<index>.weight_kg`); nothing changes (`ticket_unchanged`); a field that moves the stock (the weights, the discounts...) on a ticket in the stock (`ticket_in_stock`)", body = ErrorBody),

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
            },
        )
        .await?;
    Ok(Json(TicketBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    delete,
    path = "/tickets/{id}",
    operation_id = "weighing_ticket_remove",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    responses(
        (status = 200, description = "The ticket, removed; its `external_id` stays taken in the scale", body = TicketBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The ticket is in the stock: `requested`, `posted`, or `reversal_requested` (`ticket_in_stock`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .remove_ticket
        .handle(&actor, RemoveTicketRequest { id })
        .await?;
    Ok(Json(TicketBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/purge",
    operation_id = "weighing_ticket_purge",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    responses(
        (status = 200, description = "The ticket as it was before being deleted for good, removed or not; its `external_id` is free in the scale again", body = TicketBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner purges (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket went to the stock at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The ticket is in the stock (`ticket_in_stock`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .purge_ticket
        .handle(&actor, PurgeTicketRequest { id })
        .await?;
    Ok(Json(TicketBody::new(&response.data, &response.labels)))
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
        description = "`harvest_id`: a harvest of the company for the ticket's stock, or `null` to let the stock pick it by the ticket's date; absent keeps the ticket's choice. Send `{}` to keep it"
    ),
    responses(
        (status = 200, description = "The ticket sent through the stock check again, its refusal cleared: `requested` (the stock is asked again), `awaiting_links`, or `skipped`", body = TicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed; or no such harvest in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The ticket is not `rejected` or `reverted` (`ticket_not_repostable`)", body = ErrorBody),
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
            },
        )
        .await?;
    Ok(Json(TicketBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/revert",
    operation_id = "weighing_ticket_revert",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    responses(
        (status = 200, description = "The ticket, `reversal_requested`: the stock is asked to reverse its movement, and answers by making it `reverted` or back `posted` with the refusal in `stock_rejection`", body = TicketBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The ticket is not `posted` (`ticket_not_posted`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn revert(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .revert_ticket
        .handle(&actor, RevertTicketRequest { id })
        .await?;
    Ok(Json(TicketBody::new(&response.data, &response.labels)))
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
        description = "What the scale automation saw. `present` and `observed_at` (ISO 8601 with an offset, by the scale PC's clock) are required. `removed_at_scale_at` (ISO 8601 with an offset) is optional and only with `present: false`. Reports are ordered by `observed_at`: one not after the last accepted report changes nothing. A report up to 5 minutes ahead of the server is clamped to the server's clock; more is `clock_skew`; before the ticket's arrival minus 5 minutes is `invalid`"
    ),
    responses(
        (status = 204, description = "Accepted, including a repeat and a report that changed nothing. A `present: false` opens an alert (at most one not-back episode per ticket) and, at most once per ticket every 24 hours, a WhatsApp to the scale's responsible; a `present: true` closes it. Nothing else of the ticket changes"),
        (status = 400, description = "Malformed request or path (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The scale does not exist, belongs to another company, or was removed: one identical answer for the three (`not_found`); or no ticket with that `external_id` in the scale (`scale_ticket_not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was removed in the system (`ticket_conflict`), or a write at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`external_id` in the path, `present`, `observed_at` (no offset, year 0001 or 9999, or before the ticket's arrival minus 5 minutes) or `removed_at_scale_at` invalid (`invalid`, with `field`); or `observed_at` more than 5 minutes ahead of the server (`clock_skew`)", body = ErrorBody),
        (status = 429, description = "More than 60 reports a minute for the key (`too_many_requests`, with `Retry-After`), or a 6th alert for the ticket in 24 hours (`scale_removal_limit`)", body = ErrorBody),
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

#[utoipa::path(
    post,
    path = "/tickets/{id}/scale-removal/keep",
    operation_id = "weighing_ticket_keep_scale_removal",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    responses(
        (status = 200, description = "\"Manter no sistema\": the ticket with its alert of deletion at the scale cleared (`scale_removal.status` is `kept`, with who and when), and the history line recorded. Nothing else changes", body = TicketBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket was changed at the same time, or the alert came back meanwhile (`conflict`)", body = ErrorBody),
        (status = 422, description = "The ticket has no open alert of deletion at the scale (`scale_removal_not_open`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn keep_scale_removal(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .keep_scale_removal
        .handle(&actor, KeepScaleRemovalRequest { id })
        .await?;
    Ok(Json(TicketBody::new(&response.data, &response.labels)))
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
