use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{FarmingState, present};
use crate::application::usecases::harvest_record::get::GetHarvestRecordRequest;
use crate::application::usecases::harvest_record::list::ListHarvestRecordsRequest;
use crate::application::usecases::harvest_record::merchant_tickets::{
    ListMerchantTicketsRequest, MerchantAccess, MerchantTickets,
};
use crate::application::usecases::harvest_record::purge::PurgeHarvestRecordRequest;
use crate::application::usecases::harvest_record::register::RegisterHarvestRecordRequest;
use crate::application::usecases::harvest_record::remove::RemoveHarvestRecordRequest;
use crate::application::usecases::harvest_record::update::UpdateHarvestRecordRequest;
use crate::application::usecases::harvest_record::{
    HarvestRecordDetails, TicketChoice, TicketState,
};

/// A ticket of the grain merchant linked to the farm
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
pub struct HarvestRecordTicketBody {
    grain_merchant_id: Uuid,
    id: Uuid,
}

impl From<HarvestRecordTicketBody> for TicketChoice {
    fn from(body: HarvestRecordTicketBody) -> Self {
        Self {
            grain_merchant_id: body.grain_merchant_id,
            id: body.id,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterHarvestRecordBody {
    planting_id: Uuid,
    #[schema(example = "2026-03-10")]
    harvested_on: NaiveDate,
    #[schema(example = 30_000_000)]
    net_grams: i64,
    #[schema(example = 28_500_000)]
    final_grams: i64,
    destination_id: Option<Uuid>,
    #[schema(example = "4521")]
    ticket_code: Option<String>,
    ticket: Option<HarvestRecordTicketBody>,
    notes: Option<String>,
    weight_confirmed: Option<bool>,
    ticket_code_confirmed: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateHarvestRecordBody {
    #[schema(example = "2026-03-10")]
    harvested_on: Option<NaiveDate>,
    #[schema(example = 30_000_000)]
    net_grams: Option<i64>,
    #[schema(example = 28_500_000)]
    final_grams: Option<i64>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    destination_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, example = "4521")]
    ticket_code: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<HarvestRecordTicketBody>)]
    ticket: Option<Option<HarvestRecordTicketBody>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    notes: Option<Option<String>>,
    weight_confirmed: Option<bool>,
    ticket_code_confirmed: Option<bool>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum HarvestRecordTicketStateData {
    Same,
    Changed,
    Gone,
}

impl From<TicketState> for HarvestRecordTicketStateData {
    fn from(state: TicketState) -> Self {
        match state {
            TicketState::Same => Self::Same,
            TicketState::Changed => Self::Changed,
            TicketState::Gone => Self::Gone,
        }
    }
}

/// The grain merchant's ticket the colheita is linked to, as it was when it was chosen
#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestRecordTicketData {
    grain_merchant_id: Uuid,
    #[schema(required = true, example = "Cerealista Boa Safra")]
    grain_merchant_name: Option<String>,
    #[schema(example = "4521")]
    code: String,
    #[schema(example = "2026-03-10")]
    weighed_on: NaiveDate,
    #[schema(example = 30_000_000)]
    net_grams: i64,
    #[schema(example = 28_500_000)]
    final_grams: i64,
    /// The ticket now, against the one chosen; `null` for who doesn't read the grain merchant's tickets
    #[schema(required = true)]
    state: Option<HarvestRecordTicketStateData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestRecordData {
    id: Uuid,
    planting_id: Uuid,
    #[schema(required = true)]
    field_id: Option<Uuid>,
    #[schema(required = true, example = "Talhão A")]
    field_name: Option<String>,
    #[schema(required = true, example = "Paraúna")]
    property_name: Option<String>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    #[schema(example = "2026-03-10")]
    harvested_on: NaiveDate,
    #[schema(example = 30_000_000)]
    net_grams: i64,
    #[schema(example = 28_500_000)]
    final_grams: i64,
    #[schema(required = true)]
    destination_id: Option<Uuid>,
    #[schema(required = true, example = "Cerealista Boa Safra")]
    destination_name: Option<String>,
    #[schema(required = true, example = "4521")]
    ticket_code: Option<String>,
    /// `null` for an integration key too
    #[schema(required = true)]
    ticket: Option<HarvestRecordTicketData>,
    #[schema(required = true)]
    notes: Option<String>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&HarvestRecordDetails> for HarvestRecordData {
    fn from(details: &HarvestRecordDetails) -> Self {
        let record = &details.record;
        Self {
            id: record.id(),
            planting_id: record.planting_id(),
            field_id: details.field_id,
            field_name: details.field_name.clone(),
            property_name: details.property_name.clone(),
            harvest_id: details.harvest_id,
            harvest_name: details.harvest_name.clone(),
            harvested_on: record.harvested_on(),
            net_grams: record.net_grams(),
            final_grams: record.final_grams(),
            destination_id: record.destination_id(),
            destination_name: details.destination_name.clone(),
            ticket_code: record.ticket_code().map(str::to_string),
            ticket: record
                .ticket()
                .zip(details.ticket.as_ref())
                .map(|(ticket, details)| HarvestRecordTicketData {
                    grain_merchant_id: ticket.company_id,
                    grain_merchant_name: details.grain_merchant_name.clone(),
                    code: ticket.code.clone(),
                    weighed_on: ticket.weighed_on,
                    net_grams: ticket.net_grams,
                    final_grams: ticket.final_grams,
                    state: details.state.map(Into::into),
                }),
            notes: record.notes().map(str::to_string),
            created_at: record.created_at(),
            deleted_at: record.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestRecordBody {
    data: HarvestRecordData,
}

impl HarvestRecordBody {
    fn new(details: &HarvestRecordDetails) -> Self {
        Self {
            data: details.into(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestRecordListBody {
    data: Vec<HarvestRecordData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HarvestRecordListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    planting_id: Option<Uuid>,
    field_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    property_id: Option<Uuid>,
    destination_id: Option<Uuid>,
    #[param(example = "4521")]
    ticket_code: Option<String>,
    #[param(example = "2026-03-01")]
    harvested_from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    harvested_to: Option<NaiveDate>,
}

#[utoipa::path(
    post,
    path = "/harvest-records",
    operation_id = "farming_harvest_record_register",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per colheita, sent again with every retry of the same request. For 7 days, the same key and body answer the colheita the first request saved, and save nothing")),
    request_body = RegisterHarvestRecordBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the colheita the first request saved, as it is now; nothing is saved", body = HarvestRecordBody),
        (status = 201, description = "The colheita (one load or one total) of the plantio, weights in grams; the stock doesn't change", body = HarvestRecordBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field_harvest:create`, or a `ticket` from an integration key, the assistant, or who has no `ticket:read` in the grain merchant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such plantio or partner in the company, no such ticket of the farm in the linked grain merchant, the plantio was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "The plantio changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The talhão was removed (`field_removed`), or invalid data (`invalid`, with `field`: a weight of 0 or below, a peso final above the peso líquido, a date in the future); a peso líquido from 60.000 kg without `weight_confirmed` (`weight_confirmation_required`, `field` `net_grams`); the ticket code of another colheita of the company not removed, ignoring case, without `ticket_code_confirmed` (`ticket_code_confirmation_required`, `field` `ticket_code`; the message says the other one's date, talhão and weight to who has `field_harvest:read`); the `Idempotency-Key` already saved a colheita with another body, or one corrected since for a caller without `field_harvest:read` (`idempotency_key_reused`), or that colheita was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): FarmingState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterHarvestRecordBody>,
) -> Result<(StatusCode, Json<HarvestRecordBody>), UseCaseError> {
    let response = usecases
        .register_harvest_record
        .handle(
            &actor,
            RegisterHarvestRecordRequest {
                retry,
                planting_id: body.planting_id,
                harvested_on: body.harvested_on,
                net_grams: body.net_grams,
                final_grams: body.final_grams,
                destination_id: body.destination_id,
                ticket_code: body.ticket_code,
                ticket: body.ticket.map(Into::into),
                notes: body.notes,
                weight_confirmed: body.weight_confirmed.unwrap_or(false),
                ticket_code_confirmed: body.ticket_code_confirmed.unwrap_or(false),
            },
        )
        .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((status, Json(HarvestRecordBody::new(&response.data))))
}

#[utoipa::path(
    get,
    path = "/harvest-records",
    operation_id = "farming_harvest_record_list",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(HarvestRecordListQuery),
    responses(
        (status = 200, description = "The company's colheitas not removed, by `harvested_on` (newest first)", body = HarvestRecordListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field_harvest:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is not a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page, ticket code, or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): FarmingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<HarvestRecordListQuery>,
) -> Result<Json<HarvestRecordListBody>, UseCaseError> {
    let response = usecases
        .list_harvest_records
        .handle(
            &actor,
            ListHarvestRecordsRequest {
                page: query.page,
                per_page: query.per_page,
                planting_id: query.planting_id,
                field_id: query.field_id,
                harvest_id: query.harvest_id,
                property_id: query.property_id,
                destination_id: query.destination_id,
                ticket_code: query.ticket_code,
                harvested_from: query.harvested_from,
                harvested_to: query.harvested_to,
            },
        )
        .await?;
    Ok(Json(HarvestRecordListBody {
        data: response.data.iter().map(HarvestRecordData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/harvest-records/{id}",
    operation_id = "farming_harvest_record_get",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The colheita's id")),
    responses(
        (status = 200, description = "The colheita; a safra or partner the other module no longer finds has its name `null`", body = HarvestRecordBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field_harvest:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such colheita in the company, it was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<HarvestRecordBody>, UseCaseError> {
    let response = usecases
        .get_harvest_record
        .handle(&actor, GetHarvestRecordRequest { id })
        .await?;
    Ok(Json(HarvestRecordBody::new(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/harvest-records/{id}",
    operation_id = "farming_harvest_record_update",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The colheita's id")),
    request_body(
        content = UpdateHarvestRecordBody,
        description = "Only the fields that change (`null` clears the destination, the ticket code, the linked ticket, and the notes); the plantio cannot change, and any other field answers 400. An integration key always reads `ticket` `null`, so its `null` changes nothing: only a person unlinks the ticket"
    ),
    responses(
        (status = 200, description = "The colheita with the changes", body = HarvestRecordBody),
        (status = 400, description = "Malformed request or an unknown field such as `planting_id` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field_harvest:update`, or a `ticket` from an integration key, the assistant, or who has no `ticket:read` in the grain merchant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such colheita or partner in the company, no such ticket of the farm in the linked grain merchant, the colheita was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`: a weight of 0 or below, a peso final above the peso líquido, a date in the future); a peso líquido changed to 60.000 kg or more without `weight_confirmed` (`weight_confirmation_required`, `field` `net_grams`); the ticket code changed to the one of another colheita of the company not removed, ignoring case, without `ticket_code_confirmed` (`ticket_code_confirmation_required`, `field` `ticket_code`; the message says the other one's date, talhão and weight to who has `field_harvest:read`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateHarvestRecordBody>,
) -> Result<Json<HarvestRecordBody>, UseCaseError> {
    let response = usecases
        .update_harvest_record
        .handle(
            &actor,
            UpdateHarvestRecordRequest {
                id,
                harvested_on: body.harvested_on,
                net_grams: body.net_grams,
                final_grams: body.final_grams,
                destination_id: body.destination_id,
                ticket_code: body.ticket_code,
                ticket: body.ticket.map(|ticket| ticket.map(Into::into)),
                notes: body.notes,
                weight_confirmed: body.weight_confirmed.unwrap_or(false),
                ticket_code_confirmed: body.ticket_code_confirmed.unwrap_or(false),
            },
        )
        .await?;
    Ok(Json(HarvestRecordBody::new(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/harvest-records/{id}",
    operation_id = "farming_harvest_record_remove",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The colheita's id")),
    responses(
        (status = 200, description = "The colheita, removed: it no longer counts in the figures", body = HarvestRecordBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field_harvest:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such colheita in the company, it was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<HarvestRecordBody>, UseCaseError> {
    let response = usecases
        .remove_harvest_record
        .handle(&actor, RemoveHarvestRecordRequest { id })
        .await?;
    Ok(Json(HarvestRecordBody::new(&response.data)))
}

#[utoipa::path(
    post,
    path = "/harvest-records/{id}/purge",
    operation_id = "farming_harvest_record_purge",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The colheita's id")),
    responses(
        (status = 200, description = "The colheita as it was before it was erased for good", body = HarvestRecordBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the owner purges (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such colheita in the company, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<HarvestRecordBody>, UseCaseError> {
    let response = usecases
        .purge_harvest_record
        .handle(&actor, PurgeHarvestRecordRequest { id })
        .await?;
    Ok(Json(HarvestRecordBody::new(&response.data)))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct GrainMerchantTicketListQuery {
    #[param(example = "2026-03-01")]
    weighed_from: NaiveDate,
    #[param(example = "2026-03-31")]
    weighed_to: NaiveDate,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum GrainMerchantAccessData {
    Ok,
    Forbidden,
    PartnerRemoved,
    DocumentMismatch,
}

impl From<MerchantAccess> for GrainMerchantAccessData {
    fn from(access: MerchantAccess) -> Self {
        match access {
            MerchantAccess::Ok => Self::Ok,
            MerchantAccess::Forbidden => Self::Forbidden,
            MerchantAccess::PartnerRemoved => Self::PartnerRemoved,
            MerchantAccess::DocumentMismatch => Self::DocumentMismatch,
        }
    }
}

/// What a colheita of the farm took of the ticket
#[derive(Debug, Serialize, ToSchema)]
pub struct GrainMerchantTicketUseData {
    harvest_record_id: Uuid,
    #[schema(example = "2026-03-10")]
    harvested_on: NaiveDate,
    #[schema(required = true, example = "Talhão A")]
    field_name: Option<String>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    #[schema(example = 15_000_000)]
    net_grams: i64,
    #[schema(example = 14_250_000)]
    final_grams: i64,
}

impl From<HarvestRecordDetails> for GrainMerchantTicketUseData {
    fn from(details: HarvestRecordDetails) -> Self {
        Self {
            harvest_record_id: details.record.id(),
            harvested_on: details.record.harvested_on(),
            field_name: details.field_name,
            harvest_name: details.harvest_name,
            net_grams: details.record.net_grams(),
            final_grams: details.record.final_grams(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainMerchantTicketData {
    id: Uuid,
    #[schema(example = "4521")]
    code: String,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(example = "2026-03-10")]
    weighed_on: NaiveDate,
    #[schema(example = 30_000_000)]
    net_grams: i64,
    #[schema(example = 28_500_000)]
    final_grams: i64,
    /// Already linked to a colheita of the farm
    used: bool,
    /// Those colheitas, oldest first; empty for who has no `field_harvest:read`
    uses: Vec<GrainMerchantTicketUseData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainMerchantTicketsData {
    grain_merchant_id: Uuid,
    #[schema(example = "Cerealista Boa Safra")]
    grain_merchant_name: String,
    access: GrainMerchantAccessData,
    tickets: Vec<GrainMerchantTicketData>,
    /// The period has more than the 100 newest tickets listed
    more: bool,
}

impl From<MerchantTickets> for GrainMerchantTicketsData {
    fn from(found: MerchantTickets) -> Self {
        Self {
            grain_merchant_id: found.merchant.company_id,
            grain_merchant_name: found.merchant.name,
            access: found.access.into(),
            tickets: found
                .tickets
                .into_iter()
                .map(|offered| GrainMerchantTicketData {
                    id: offered.ticket.id,
                    weighed_on: offered.ticket.weighed_on(),
                    code: offered.ticket.code,
                    product_name: offered.ticket.product_name,
                    net_grams: offered.ticket.net_grams,
                    final_grams: offered.ticket.final_grams,
                    used: offered.used,
                    uses: offered.uses.into_iter().map(Into::into).collect(),
                })
                .collect(),
            more: found.more,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainMerchantTicketListBody {
    data: Vec<GrainMerchantTicketsData>,
}

#[utoipa::path(
    get,
    path = "/harvest-records/grain-merchant-tickets",
    operation_id = "farming_grain_merchant_ticket_list",
    tag = "farming",
    security(("session" = [])),
    params(GrainMerchantTicketListQuery),
    responses(
        (status = 200, description = "Per grain merchant linked to the farm, the farm's own inbound tickets in its stock weighed in the period, newest first, at most 100. `access` is the first that applies: `partner_removed`, `forbidden` (no `ticket:read` there), `document_mismatch` (the farm's record there no longer has its document), or `ok`, the only one with tickets", body = GrainMerchantTicketListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field_harvest:create` and `field_harvest:update`, or not a person: an integration key or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is not a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "The end before the start (`invalid`, `field` `weighed_to`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list_grain_merchant_tickets(
    State(usecases): FarmingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<GrainMerchantTicketListQuery>,
) -> Result<Json<GrainMerchantTicketListBody>, UseCaseError> {
    let response = usecases
        .list_merchant_tickets
        .handle(
            &actor,
            ListMerchantTicketsRequest {
                weighed_from: query.weighed_from,
                weighed_to: query.weighed_to,
            },
        )
        .await?;
    Ok(Json(GrainMerchantTicketListBody {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}
