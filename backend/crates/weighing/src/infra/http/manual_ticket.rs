use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody, IdempotentJson};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::ticket::{TicketBody, TicketOriginData};
use crate::application::usecases::ticket::check_duplicates::{
    CheckManualDuplicatesRequest, CheckManualDuplicatesUseCase,
};
use crate::application::usecases::ticket::decide_manual::{
    DecideManualTicketRequest, DecideManualTicketUseCase, ManualTicketDecision,
};
use crate::application::usecases::ticket::register_manual::{
    RegisterManualTicketRequest, RegisterManualTicketUseCase,
};
use crate::enterprise::value_objects::manual_discount::ManualDiscountKind;

pub struct ManualTicketUseCases {
    pub register: RegisterManualTicketUseCase,
    pub check_duplicates: CheckManualDuplicatesUseCase,
    pub decide: DecideManualTicketUseCase,
}

type ManualTicketState = State<Arc<ManualTicketUseCases>>;

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ManualPartnersBody {
    #[serde(default)]
    producer: Option<Uuid>,
    #[serde(default)]
    customer: Option<Uuid>,
    #[serde(default)]
    carrier: Option<Uuid>,
    #[serde(default)]
    driver: Option<Uuid>,
    #[serde(default)]
    grain_merchant: Option<Uuid>,
}

impl ManualPartnersBody {
    fn chosen(self) -> Vec<(PartnerType, Uuid)> {
        [
            (PartnerType::Producer, self.producer),
            (PartnerType::Customer, self.customer),
            (PartnerType::Carrier, self.carrier),
            (PartnerType::Driver, self.driver),
            (PartnerType::GrainMerchant, self.grain_merchant),
        ]
        .into_iter()
        .filter_map(|(partner_type, id)| id.map(|id| (partner_type, id)))
        .collect()
    }
}

/// Percentages of the net weight; the system works out the kilograms.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ManualDiscountsBody {
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "4")]
    moisture: Option<Decimal>,
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "1")]
    impurity: Option<Decimal>,
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    burnt: Option<Decimal>,
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    broken: Option<Decimal>,
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    damaged: Option<Decimal>,
}

impl ManualDiscountsBody {
    pub fn typed(self) -> Vec<(ManualDiscountKind, Decimal)> {
        [
            (ManualDiscountKind::Moisture, self.moisture),
            (ManualDiscountKind::Impurity, self.impurity),
            (ManualDiscountKind::Burnt, self.burnt),
            (ManualDiscountKind::Broken, self.broken),
            (ManualDiscountKind::Damaged, self.damaged),
        ]
        .into_iter()
        .filter_map(|(kind, percentage)| percentage.map(|percentage| (kind, percentage)))
        .collect()
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterManualTicketBody {
    #[schema(example = "inbound")]
    direction: String,
    product_id: Uuid,
    #[serde(default)]
    partners: Option<ManualPartnersBody>,
    #[serde(default)]
    own_stock: Option<bool>,
    #[schema(example = 45_000)]
    gross_weight_kg: i32,
    #[schema(example = 15_000)]
    tare_weight_kg: i32,
    #[serde(default)]
    manual_discounts: Option<ManualDiscountsBody>,
    #[serde(default)]
    #[schema(example = "2026-12-15T13:50:00-03:00")]
    first_weighing_at: Option<DateTime<Utc>>,
    #[schema(example = "2026-12-15T14:20:00-03:00")]
    second_weighing_at: DateTime<Utc>,
    #[serde(default)]
    #[schema(example = "ABC1D23")]
    tractor_plate: Option<String>,
    #[serde(default)]
    trailer_plates: Option<Vec<String>>,
    #[serde(default)]
    harvest_id: Option<Uuid>,
    #[serde(default)]
    #[schema(example = "paper_ticket")]
    reason: Option<String>,
    #[serde(default)]
    #[schema(example = "Balança da filial em manutenção")]
    reason_text: Option<String>,
    #[serde(default)]
    #[schema(example = "000123")]
    source_document: Option<String>,
    #[serde(default)]
    weight_confirmed: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DuplicateCheckBody {
    #[serde(default)]
    #[schema(example = "ABC1D23")]
    tractor_plate: Option<String>,
    #[schema(example = "inbound")]
    direction: String,
    #[schema(example = "2026-12-15T14:20:00-03:00")]
    second_weighing_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ApproveManualTicketBody {
    #[schema(example = 3)]
    version: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RefuseManualTicketBody {
    #[schema(example = 3)]
    version: i32,
    #[schema(example = "O peso não confere com o papel")]
    reason: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DuplicateMatchData {
    id: Uuid,
    #[schema(example = "48213")]
    code: String,
    origin: TicketOriginData,
    second_weighing_at: DateTime<Utc>,
}

/// `matches` is present only when the caller can also read tickets (owner
/// or `ticket:read`).
#[derive(Debug, Serialize, ToSchema)]
pub struct DuplicateCheckData {
    #[schema(example = 1)]
    count: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    matches: Option<Vec<DuplicateMatchData>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DuplicateCheckBodyData {
    data: DuplicateCheckData,
}

#[utoipa::path(
    post,
    path = "/manual-tickets",
    operation_id = "weighing_manual_ticket_register",
    tag = "weighing",
    security(("session" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per ticket, sent again with every retry of the same request. For 7 days, the same key and body answer the ticket the first request saved, and save nothing")),
    request_body(
        content = RegisterManualTicketBody,
        description = "A ticket typed by a person, with no scale. The product and partners come from the company's registries. The producer is `partners.producer` or `own_stock: true`, never both and never neither; `broker`, `employee`, and `supplier` are not roles here (400). `tractor_plate` is required, with at least one digit. `first_weighing_at` absent is the second weighing's. `reason` is optional: `scale_down`, `other_scale`, `paper_ticket`, or `other`; absent or `null`, the ticket keeps `other` with the text \"Não informado\". `reason_text` only with `other`, at least 10 characters, technical ceiling of 10.000, one line. `source_document` is optional, up to 60 characters, with at least one letter or digit. `manual_discounts`, on an entry only: the percentage of each kind, 0 to 100 with up to 3 decimal places; the kilograms are worked out as the scale's. At most 5 trailer plates. From 60.000 kg of gross weight, `weight_confirmed: true` is required; above 100.000 kg it is refused"
    ),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the ticket the first request saved, as it is now for a caller with `ticket:read`, and as it was created, without what the stock answered since, for any other; nothing is saved and no number is used", body = TicketBody),
        (status = 201, description = "The manual ticket, numbered `M-{n}` in `scale_code` and `external_id`, with `origin: manual` and its `manual` data; it went to the stock (`requested`), waits for a person because a scale ticket of the same load is in the stock (`rejected` with `possible_duplicate`), waits for the approval of a responsible person (`rejected` with `awaiting_approval`), or never goes (`skipped`, final weight 0)", body = TicketBody),
        (status = 400, description = "Malformed request, unknown field or invalid `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `manual_ticket:create`, or not a person (an integration key, even with `ticket:create`) (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such product, partner, or harvest in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "A write at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`: a weight, a time after now, the reason or its text, the document, a plate or no tractor plate, more than 5 trailer plates, `partners.producer`, `manual_discounts` on an exit or above 100%, `manual_discounts.<kind>`); the gross weight from 60.000 kg without `weight_confirmed` (`weight_confirmation_required`, `field` `gross_weight_kg`); a product not measured in kilograms (`product_not_in_kilograms`); a date in a harvest with a closing in force (`manual_ticket_harvest_closed`, with `harvest_id`). Nothing is written; the `Idempotency-Key` already saved a ticket with another body, or one corrected since for a caller without `ticket:read` (`idempotency_key_reused`), or that ticket was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): ManualTicketState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterManualTicketBody>,
) -> Result<(StatusCode, Json<TicketBody>), UseCaseError> {
    let response = usecases
        .register
        .handle(
            &actor,
            RegisterManualTicketRequest {
                direction: body.direction,
                product_id: body.product_id,
                partners: body.partners.unwrap_or_default().chosen(),
                own_stock: body.own_stock.unwrap_or(false),
                gross_weight_kg: body.gross_weight_kg,
                tare_weight_kg: body.tare_weight_kg,
                discounts: body.manual_discounts.unwrap_or_default().typed(),
                first_weighing_at: body.first_weighing_at,
                second_weighing_at: body.second_weighing_at,
                tractor_plate: body.tractor_plate,
                trailer_plates: body.trailer_plates.unwrap_or_default(),
                harvest_id: body.harvest_id,
                reason: body.reason,
                reason_text: body.reason_text,
                source_document: body.source_document,
                weight_confirmed: body.weight_confirmed.unwrap_or(false),
                retry,
            },
        )
        .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((
        status,
        Json(TicketBody::new(&response.data, &response.labels, &actor)),
    ))
}

#[utoipa::path(
    post,
    path = "/manual-tickets/duplicate-check",
    operation_id = "weighing_manual_ticket_duplicate_check",
    tag = "weighing",
    security(("session" = [])),
    request_body(
        content = DuplicateCheckBody,
        description = "The tractor plate, direction, and second weighing of a manual ticket about to be saved. Writes nothing"
    ),
    responses(
        (status = 200, description = "How many tickets not removed (scale or manual) have that tractor plate and direction with a second weighing on the same day in Brasília time (`count`, 0 without a plate), and, only for a caller who can read tickets, the first 5 by second weighing (`matches`). The answer never carries a plate or a name", body = DuplicateCheckBodyData),
        (status = 400, description = "Malformed request or unknown field (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `manual_ticket:create`, or not a person (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid plate or direction (`invalid`, with `field`; the message never repeats the value)", body = ErrorBody),
        (status = 429, description = "More than 60 checks a minute by the user (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn check_duplicates(
    State(usecases): ManualTicketState,
    actor: Actor,
    ApiJson(body): ApiJson<DuplicateCheckBody>,
) -> Result<Json<DuplicateCheckBodyData>, UseCaseError> {
    let response = usecases
        .check_duplicates
        .handle(
            &actor,
            CheckManualDuplicatesRequest {
                tractor_plate: body.tractor_plate,
                direction: body.direction,
                second_weighing_at: body.second_weighing_at,
            },
        )
        .await?;
    Ok(Json(DuplicateCheckBodyData {
        data: DuplicateCheckData {
            count: response.data.count,
            matches: response.data.matches.map(|matches| {
                matches
                    .into_iter()
                    .map(|found| DuplicateMatchData {
                        id: found.id,
                        code: found.code,
                        origin: if found.manual {
                            TicketOriginData::Manual
                        } else {
                            TicketOriginData::Scale
                        },
                        second_weighing_at: found.second_weighing_at,
                    })
                    .collect()
            }),
        },
    }))
}

#[utoipa::path(
    post,
    path = "/manual-tickets/{id}/approve",
    operation_id = "weighing_manual_ticket_approve",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body(content = ApproveManualTicketBody, description = "`version`: the one in `manual.approval` of the ticket the person read"),
    responses(
        (status = 200, description = "The manual ticket, approved by the caller, and on its way to the stock (`requested`), unless it needs a person for another reason. A ticket refused before can be approved too", body = TicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `manual_ticket:manage` or `ticket:read`, or not a person: an integration key or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket changed since `version` was read, or someone decided at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The ticket is not waiting (`manual_ticket_not_waiting`), or its date or harvest has a closing in force (`manual_ticket_harvest_closed`, with `harvest_id`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn approve(
    State(usecases): ManualTicketState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ApproveManualTicketBody>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .decide
        .handle(
            &actor,
            DecideManualTicketRequest {
                id,
                version: body.version,
                decision: ManualTicketDecision::Approve,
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
    path = "/manual-tickets/{id}/refuse",
    operation_id = "weighing_manual_ticket_refuse",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The ticket's id")),
    request_body(content = RefuseManualTicketBody, description = "`version`: the one in `manual.approval` of the ticket the person read; `reason`: 3 to 10.000 characters"),
    responses(
        (status = 200, description = "The manual ticket, refused with its reason; it is kept, out of the stock, and any correction puts it back to wait", body = TicketBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `manual_ticket:manage` or `ticket:read`, or not a person: an integration key or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such ticket in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The ticket changed since `version` was read, or someone decided at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The ticket is not waiting (`manual_ticket_not_waiting`), or invalid reason (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn refuse(
    State(usecases): ManualTicketState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RefuseManualTicketBody>,
) -> Result<Json<TicketBody>, UseCaseError> {
    let response = usecases
        .decide
        .handle(
            &actor,
            DecideManualTicketRequest {
                id,
                version: body.version,
                decision: ManualTicketDecision::Refuse {
                    reason: body.reason,
                },
            },
        )
        .await?;
    Ok(Json(TicketBody::new(
        &response.data,
        &response.labels,
        &actor,
    )))
}
