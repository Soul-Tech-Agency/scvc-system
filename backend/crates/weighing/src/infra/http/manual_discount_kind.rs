use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::manual_ticket::ManualTicketState;
use super::present;
use crate::application::repositories::traits::manual_discount_kind_repository::ManualDiscountKindView;
use crate::application::usecases::manual_discount_kind::get::GetManualDiscountKindRequest;
use crate::application::usecases::manual_discount_kind::list::ListManualDiscountKindsRequest;
use crate::application::usecases::manual_discount_kind::register::RegisterManualDiscountKindRequest;
use crate::application::usecases::manual_discount_kind::remove::RemoveManualDiscountKindRequest;
use crate::application::usecases::manual_discount_kind::update::UpdateManualDiscountKindRequest;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterManualDiscountKindBody {
    #[schema(example = "Umidade")]
    name: String,
    #[serde(default)]
    moisture: Option<bool>,
    #[serde(default)]
    #[schema(example = "%")]
    unit: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateManualDiscountKindBody {
    #[serde(default)]
    #[schema(example = "Umidade")]
    name: Option<String>,
    #[serde(default)]
    moisture: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, example = "%")]
    unit: Option<Option<String>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ManualDiscountKindData {
    id: Uuid,
    #[schema(example = "Umidade")]
    name: String,
    moisture: bool,
    #[schema(required = true, example = "%")]
    unit: Option<String>,
    in_use: bool,
    created_at: DateTime<Utc>,
}

impl ManualDiscountKindData {
    fn new(view: &ManualDiscountKindView) -> Self {
        Self {
            id: view.kind.id(),
            name: view.kind.name().unwrap_or_default().to_string(),
            moisture: view.kind.moisture(),
            unit: view.kind.unit().map(str::to_string),
            in_use: view.in_use,
            created_at: view.kind.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ManualDiscountKindBody {
    data: ManualDiscountKindData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ManualDiscountKindListBody {
    data: Vec<ManualDiscountKindData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ManualDiscountKindListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "umidade")]
    search: Option<String>,
    moisture: Option<bool>,
}

fn body(view: &ManualDiscountKindView) -> Json<ManualDiscountKindBody> {
    Json(ManualDiscountKindBody {
        data: ManualDiscountKindData::new(view),
    })
}

#[utoipa::path(
    get,
    path = "/manual-discount-kinds",
    operation_id = "weighing_manual_discount_kind_list",
    tag = "weighing",
    security(("session" = [])),
    params(ManualDiscountKindListQuery),
    responses(
        (status = 200, description = "The company's discount kinds of manual tickets, paginated, ordered by name (without accents or capitals), then `id`; `search` matches part of the name, without accents, capitals, or punctuation; `in_use` tells whether any ticket (removed ones included) uses the kind, which then cannot be removed", body = ManualDiscountKindListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not the owner and none of `manual_ticket:create`, `ticket:read`, `discount_alias:read`, or not a person (an integration key) (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or search (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): ManualTicketState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ManualDiscountKindListQuery>,
) -> Result<Json<ManualDiscountKindListBody>, UseCaseError> {
    let response = usecases
        .list_kinds
        .handle(
            &actor,
            ListManualDiscountKindsRequest {
                page: query.page,
                per_page: query.per_page,
                search: query.search,
                moisture: query.moisture,
            },
        )
        .await?;
    Ok(Json(ManualDiscountKindListBody {
        data: response
            .data
            .iter()
            .map(ManualDiscountKindData::new)
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/manual-discount-kinds/{id}",
    operation_id = "weighing_manual_discount_kind_get",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The discount kind's id")),
    responses(
        (status = 200, description = "The discount kind, with `in_use`", body = ManualDiscountKindBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not the owner and none of `manual_ticket:create`, `ticket:read`, `discount_alias:read`, or not a person (an integration key) (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such discount kind of manual tickets in the company (a scale's discount code is not one) (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): ManualTicketState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ManualDiscountKindBody>, UseCaseError> {
    let response = usecases
        .get_kind
        .handle(&actor, GetManualDiscountKindRequest { id })
        .await?;
    Ok(body(&response.data))
}

#[utoipa::path(
    post,
    path = "/manual-discount-kinds",
    operation_id = "weighing_manual_discount_kind_register",
    tag = "weighing",
    security(("session" = [])),
    request_body(
        content = RegisterManualDiscountKindBody,
        description = "A discount kind for manual tickets: `name`, 3 to 60 characters, one line, unique in the company without accents or capitals; `moisture: true` makes its discounts count as moisture for drying and the fee (it applies to discounts saved from then on); `unit` (optional, up to 10 characters, one line, blank is none) is the label of the measured value, such as `%`, shown with it on every ticket; the API never fills it"
    ),
    responses(
        (status = 201, description = "The discount kind", body = ManualDiscountKindBody),
        (status = 400, description = "Malformed request or unknown field (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `discount_alias:update`, or not a person (an integration key) (`forbidden`)", body = ErrorBody),
        (status = 409, description = "Another discount kind has this name (`manual_discount_kind_name_in_use`), or a write at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid name: blank, under 3 or over 60 characters, a line break or control character, or no letter or digit (`invalid` on `name`); a unit over 10 characters or with a control character (`invalid` on `unit`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): ManualTicketState,
    actor: Actor,
    ApiJson(request): ApiJson<RegisterManualDiscountKindBody>,
) -> Result<(StatusCode, Json<ManualDiscountKindBody>), UseCaseError> {
    let response = usecases
        .register_kind
        .handle(
            &actor,
            RegisterManualDiscountKindRequest {
                name: request.name,
                moisture: request.moisture.unwrap_or(false),
                unit: request.unit,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        body(&ManualDiscountKindView {
            kind: response.data,
            in_use: false,
        }),
    ))
}

#[utoipa::path(
    patch,
    path = "/manual-discount-kinds/{id}",
    operation_id = "weighing_manual_discount_kind_update",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The discount kind's id")),
    request_body(
        content = UpdateManualDiscountKindBody,
        description = "Only the fields that change. A new `name` shows on every ticket with this kind, posted ones included; a new `moisture` mark applies only to discounts saved from then on (the tickets already saved keep their flag); a new `unit` (`null` or blank clears it) shows on every ticket"
    ),
    responses(
        (status = 200, description = "The discount kind", body = ManualDiscountKindBody),
        (status = 400, description = "Malformed request or unknown field (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `discount_alias:update`, or not a person (an integration key) (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such discount kind of manual tickets in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another discount kind has this name (`manual_discount_kind_name_in_use`), or a write at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid name: blank, under 3 or over 60 characters, a line break or control character, or no letter or digit (`invalid` on `name`); a unit over 10 characters or with a control character (`invalid` on `unit`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): ManualTicketState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(request): ApiJson<UpdateManualDiscountKindBody>,
) -> Result<Json<ManualDiscountKindBody>, UseCaseError> {
    let response = usecases
        .update_kind
        .handle(
            &actor,
            UpdateManualDiscountKindRequest {
                id,
                name: request.name,
                moisture: request.moisture,
                unit: request.unit,
            },
        )
        .await?;
    Ok(body(&response.data))
}

#[utoipa::path(
    delete,
    path = "/manual-discount-kinds/{id}",
    operation_id = "weighing_manual_discount_kind_remove",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The discount kind's id")),
    responses(
        (status = 200, description = "The discount kind, deleted for good (only a kind no ticket uses)", body = ManualDiscountKindBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `discount_alias:update`, or not a person (an integration key) (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such discount kind of manual tickets in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "A write at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A ticket uses the kind, removed tickets included (`manual_discount_kind_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): ManualTicketState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ManualDiscountKindBody>, UseCaseError> {
    let response = usecases
        .remove_kind
        .handle(&actor, RemoveManualDiscountKindRequest { id })
        .await?;
    Ok(body(&response.data))
}
