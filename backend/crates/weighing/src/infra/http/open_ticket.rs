use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::WeighingState;
use super::ticket::DirectionData;
use crate::application::repositories::traits::open_ticket_repository::OpenTicketEntry;
use crate::application::usecases::open_ticket::list::ListOpenTicketsRequest;
use crate::application::usecases::open_ticket::report::ReportOpenTicketsRequest;
use crate::enterprise::value_objects::open_ticket::{OpenTicketDraft, OpenTicketSituation};

#[derive(Debug, Deserialize, ToSchema)]
pub struct OpenTicketBody {
    #[schema(example = "9001")]
    external_id: String,
    #[schema(example = "weighing")]
    situation: String,
    #[schema(example = "48213")]
    scale_code: Option<String>,
    #[schema(example = "inbound")]
    direction: Option<String>,
    #[schema(example = "SOJA EM GRAO")]
    product_name: Option<String>,
    #[schema(example = "Produtor Um")]
    producer_name: Option<String>,
    #[schema(example = "Cliente Um")]
    customer_name: Option<String>,
    #[schema(example = "ABC1D23")]
    tractor_plate: Option<String>,
    #[schema(example = 33_000)]
    gross_weight_kg: Option<i32>,
    #[schema(example = 15_000)]
    tare_weight_kg: Option<i32>,
    first_weighing_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReportOpenTicketsBody {
    tickets: Vec<OpenTicketBody>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OpenTicketListQuery {
    scale_id: Option<Uuid>,
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OpenTicketSituationData {
    Weighing,
    AwaitingFinalWeight,
}

impl From<OpenTicketSituation> for OpenTicketSituationData {
    fn from(situation: OpenTicketSituation) -> Self {
        match situation {
            OpenTicketSituation::Weighing => Self::Weighing,
            OpenTicketSituation::AwaitingFinalWeight => Self::AwaitingFinalWeight,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OpenTicketData {
    scale_id: Uuid,
    #[schema(example = "Balança da matriz")]
    scale_name: String,
    #[schema(example = "9001")]
    external_id: String,
    situation: OpenTicketSituationData,
    #[schema(required = true, example = "48213")]
    scale_code: Option<String>,
    #[schema(required = true)]
    direction: Option<DirectionData>,
    #[schema(required = true, example = "SOJA EM GRAO")]
    product_name: Option<String>,
    #[schema(required = true, example = "Produtor Um")]
    producer_name: Option<String>,
    #[schema(required = true, example = "Cliente Um")]
    customer_name: Option<String>,
    #[schema(required = true, example = "ABC1D23")]
    tractor_plate: Option<String>,
    #[schema(required = true, example = 33_000)]
    gross_weight_kg: Option<i32>,
    #[schema(required = true, example = 15_000)]
    tare_weight_kg: Option<i32>,
    #[schema(required = true)]
    first_weighing_at: Option<DateTime<Utc>>,
    reported_at: DateTime<Utc>,
}

impl From<OpenTicketEntry> for OpenTicketData {
    fn from(entry: OpenTicketEntry) -> Self {
        let ticket = entry.ticket;
        Self {
            scale_id: entry.scale_id,
            scale_name: entry.scale_name,
            external_id: ticket.external_id,
            situation: ticket.situation.into(),
            scale_code: ticket.scale_code,
            direction: ticket.direction.map(Into::into),
            product_name: ticket.product_name,
            producer_name: ticket.producer_name,
            customer_name: ticket.customer_name,
            tractor_plate: ticket.tractor_plate,
            gross_weight_kg: ticket.gross_weight_kg,
            tare_weight_kg: ticket.tare_weight_kg,
            first_weighing_at: ticket.first_weighing_at,
            reported_at: entry.reported_at,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OpenTicketListBody {
    data: Vec<OpenTicketData>,
    meta: PageMeta,
    #[schema(required = true)]
    last_reported_at: Option<DateTime<Utc>>,
}

#[utoipa::path(
    put,
    path = "/scales/{id}/open-tickets",
    operation_id = "weighing_open_ticket_report",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The scale's id")),
    request_body(
        content = ReportOpenTicketsBody,
        description = "Every ticket the scale has not finished now, at most 200: it takes the place of the last list, so a ticket that ended or was deleted at the scale is left out, and `[]` empties it. `external_id` is the id `POST /tickets` will send; `situation` is `weighing` or `awaiting_final_weight`; the rest is what the scale knows so far (a weight of 0 is one not taken yet)"
    ),
    responses(
        (status = 204, description = "The scale's list was replaced. Nothing here reaches the tickets, the stock, a total or an export"),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:create`, or, for a person, `manual_ticket:manage` too, as in `POST /tickets` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The scale does not exist, belongs to another company, or was removed (`not_found`)", body = ErrorBody),
        (status = 422, description = "An invalid value, a repeated ticket or more than 200 (`invalid`, with `field`): the last list stays", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn report(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ReportOpenTicketsBody>,
) -> Result<StatusCode, UseCaseError> {
    let tickets = body
        .tickets
        .into_iter()
        .map(|ticket| OpenTicketDraft {
            external_id: ticket.external_id,
            situation: ticket.situation,
            scale_code: ticket.scale_code,
            direction: ticket.direction,
            product_name: ticket.product_name,
            producer_name: ticket.producer_name,
            customer_name: ticket.customer_name,
            tractor_plate: ticket.tractor_plate,
            gross_weight_kg: ticket.gross_weight_kg,
            tare_weight_kg: ticket.tare_weight_kg,
            first_weighing_at: ticket.first_weighing_at,
        })
        .collect();
    usecases
        .report_open_tickets
        .handle(
            &actor,
            ReportOpenTicketsRequest {
                scale_id: id,
                tickets,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/open-tickets",
    operation_id = "weighing_open_ticket_list",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(OpenTicketListQuery),
    responses(
        (status = 200, description = "The tickets the company's scales have not finished, as last reported (`reported_at`), without the ones already registered as tickets and the lists not reported for 2 days; the oldest first weighing first. `last_reported_at` is the latest report of the scales asked for, an empty list included, and null while none of them ever reported", body = OpenTicketListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `ticket:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): WeighingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<OpenTicketListQuery>,
) -> Result<Json<OpenTicketListBody>, UseCaseError> {
    let response = usecases
        .list_open_tickets
        .handle(
            &actor,
            ListOpenTicketsRequest {
                scale_id: query.scale_id,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(OpenTicketListBody {
        data: response.data.into_iter().map(Into::into).collect(),
        meta: response.meta,
        last_reported_at: response.last_reported_at,
    }))
}
