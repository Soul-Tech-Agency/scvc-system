use axum::Json;
use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::WeighingState;
use crate::application::usecases::AliasLabels;
use crate::application::usecases::discount_alias::get::GetDiscountAliasRequest;
use crate::application::usecases::discount_alias::list::ListDiscountAliasesRequest;
use crate::application::usecases::discount_alias::received_tickets::ReceivedTicketsRequest;
use crate::application::usecases::discount_alias::update::UpdateDiscountAliasRequest;
use crate::enterprise::entities::discount_alias::DiscountAlias;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateDiscountAliasBody {
    moisture: Option<bool>,
    impurity: Option<bool>,
    /// The moisture mark counts for the tickets already received too: how many `GET /discount-aliases/{id}/received-tickets` says would change (`tickets`). Only a person may send it, never an integration key
    received_tickets: Option<u32>,
    /// Goes with `received_tickets`, never alone: how many of them that answer says would have two moistures (`with_two_moistures`)
    received_with_two_moistures: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DiscountAliasData {
    id: Uuid,
    scale_id: Uuid,
    #[schema(required = true, example = "Balança da matriz")]
    scale_name: Option<String>,
    #[schema(example = "1")]
    external_id: String,
    #[schema(required = true, example = "Umidade")]
    name: Option<String>,
    moisture: bool,
    impurity: bool,
    created_at: DateTime<Utc>,
}

impl DiscountAliasData {
    fn new(alias: &DiscountAlias, labels: &AliasLabels) -> Self {
        Self {
            id: alias.id(),
            scale_id: alias.scale_id(),
            scale_name: labels.scale_name(alias.scale_id()).map(str::to_string),
            external_id: alias.external_id().to_string(),
            name: alias.name().map(str::to_string),
            moisture: alias.moisture(),
            impurity: alias.impurity(),
            created_at: alias.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DiscountAliasBody {
    data: DiscountAliasData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DiscountAliasListBody {
    data: Vec<DiscountAliasData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DiscountAliasListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    scale_id: Option<Uuid>,
    #[param(example = "umidade")]
    search: Option<String>,
    moisture: Option<bool>,
    impurity: Option<bool>,
}

#[utoipa::path(
    get,
    path = "/discount-aliases",
    operation_id = "weighing_discount_alias_list",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(DiscountAliasListQuery),
    responses(
        (status = 200, description = "The discount kinds the company's scales sent, newest first (`created_at`, then `id`); `search` matches part of the name or of the scale code (`external_id`), without accents, capitals, or punctuation", body = DiscountAliasListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `discount_alias:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or search (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): WeighingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<DiscountAliasListQuery>,
) -> Result<Json<DiscountAliasListBody>, UseCaseError> {
    let response = usecases
        .list_discount_aliases
        .handle(
            &actor,
            ListDiscountAliasesRequest {
                page: query.page,
                per_page: query.per_page,
                scale_id: query.scale_id,
                search: query.search,
                moisture: query.moisture,
                impurity: query.impurity,
            },
        )
        .await?;
    Ok(Json(DiscountAliasListBody {
        data: response
            .data
            .iter()
            .map(|alias| DiscountAliasData::new(alias, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/discount-aliases/{id}",
    operation_id = "weighing_discount_alias_get",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The discount alias's id")),
    responses(
        (status = 200, description = "The discount kind", body = DiscountAliasBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `discount_alias:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such discount kind in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<DiscountAliasBody>, UseCaseError> {
    let response = usecases
        .get_discount_alias
        .handle(&actor, GetDiscountAliasRequest { id })
        .await?;
    Ok(Json(DiscountAliasBody {
        data: DiscountAliasData::new(&response.data, &response.labels),
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ReceivedTicketsQuery {
    moisture: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReceivedTicketsData {
    #[schema(example = 200)]
    tickets: i64,
    /// Of them, the ones that would have two moistures: their drying is no longer billed
    #[schema(example = 3)]
    with_two_moistures: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReceivedTicketsBody {
    data: ReceivedTicketsData,
}

#[utoipa::path(
    get,
    path = "/discount-aliases/{id}/received-tickets",
    operation_id = "weighing_discount_alias_received_tickets",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The discount alias's id"), ReceivedTicketsQuery),
    responses(
        (status = 200, description = "How many tickets already received would change with the mark `moisture`", body = ReceivedTicketsBody),
        (status = 400, description = "Malformed id or query (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `discount_alias:update`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such discount kind in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn received_tickets(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<ReceivedTicketsQuery>,
) -> Result<Json<ReceivedTicketsBody>, UseCaseError> {
    let response = usecases
        .discount_alias_received_tickets
        .handle(
            &actor,
            ReceivedTicketsRequest {
                id,
                moisture: query.moisture,
            },
        )
        .await?;
    Ok(Json(ReceivedTicketsBody {
        data: ReceivedTicketsData {
            tickets: response.data.tickets,
            with_two_moistures: response.data.with_two_moistures,
        },
    }))
}

#[utoipa::path(
    patch,
    path = "/discount-aliases/{id}",
    operation_id = "weighing_discount_alias_update",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The discount alias's id")),
    request_body(
        content = UpdateDiscountAliasBody,
        description = "`{ moisture: true }` marks the code as moisture (umidade), `{ moisture: false }` unmarks it, only for the tickets received afterwards unless `received_tickets` and `received_with_two_moistures` come with it (or without it, for the mark the code has); `drying` counts a ticket with a moisture discount above 0 kg as grain that went through the dryer. `{ impurity: true }` and `{ impurity: false }` do the same for impurity (impureza); a code is never both. Nothing else changes"
    ),
    responses(
        (status = 200, description = "The discount kind with its mark", body = DiscountAliasBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `discount_alias:update`, or an integration key with the received tickets (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such discount kind in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The code was changed at the same time (`conflict`), or either number of received tickets is another now, told in the message, and nothing was written (`received_tickets_changed`)", body = ErrorBody),
        (status = 422, description = "Moisture and impurity at once (`discount_mark_conflict`), or only one of the two numbers of received tickets (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateDiscountAliasBody>,
) -> Result<Json<DiscountAliasBody>, UseCaseError> {
    let response = usecases
        .update_discount_alias
        .handle(
            &actor,
            UpdateDiscountAliasRequest {
                id,
                moisture: body.moisture,
                impurity: body.impurity,
                received_tickets: body.received_tickets,
                received_with_two_moistures: body.received_with_two_moistures,
            },
        )
        .await?;
    Ok(Json(DiscountAliasBody {
        data: DiscountAliasData::new(&response.data, &response.labels),
    }))
}
