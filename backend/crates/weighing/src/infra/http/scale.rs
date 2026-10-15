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
use crate::application::usecases::scale::ScaleLabels;
use crate::application::usecases::scale::get::GetScaleRequest;
use crate::application::usecases::scale::list::ListScalesRequest;
use crate::application::usecases::scale::purge::PurgeScaleRequest;
use crate::application::usecases::scale::register::RegisterScaleRequest;
use crate::application::usecases::scale::remove::RemoveScaleRequest;
use crate::application::usecases::scale::update::UpdateScaleRequest;
use crate::enterprise::entities::scale::Scale;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterScaleBody {
    #[schema(example = "Balança da matriz")]
    name: String,
    responsible_user_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateScaleBody {
    name: Option<String>,
    responsible_user_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ScaleData {
    id: Uuid,
    #[schema(example = "Balança da matriz")]
    name: String,
    responsible_user_id: Uuid,
    #[schema(required = true, example = "Ana Souza")]
    responsible_name: Option<String>,
    #[schema(required = true)]
    last_ticket_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl ScaleData {
    fn new(scale: &Scale, labels: &ScaleLabels) -> Self {
        Self {
            id: scale.id(),
            name: scale.name().to_string(),
            responsible_user_id: scale.responsible_user_id(),
            responsible_name: labels
                .responsible_name(scale.responsible_user_id())
                .map(str::to_string),
            last_ticket_at: labels.last_ticket_at(scale.id()),
            created_at: scale.created_at(),
            deleted_at: scale.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ScaleBody {
    data: ScaleData,
}

impl ScaleBody {
    fn new(scale: &Scale, labels: &ScaleLabels) -> Self {
        Self {
            data: ScaleData::new(scale, labels),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ScaleListBody {
    data: Vec<ScaleData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ScaleListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[utoipa::path(
    post,
    path = "/scales",
    operation_id = "weighing_scale_register",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterScaleBody,
    responses(
        (status = 201, description = "The scale; its id is what the scale automation sends as `scale_id`", body = ScaleBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `scale:create` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "Another scale of the company has this name (`scale_name_in_use`), or one was registered at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The responsible is not the owner or a member with `ticket:read` (`invalid_responsible`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): WeighingState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterScaleBody>,
) -> Result<(StatusCode, Json<ScaleBody>), UseCaseError> {
    let response = usecases
        .register_scale
        .handle(
            &actor,
            RegisterScaleRequest {
                name: body.name,
                responsible_user_id: body.responsible_user_id,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(ScaleBody::new(&response.data, &response.labels)),
    ))
}

#[utoipa::path(
    get,
    path = "/scales",
    operation_id = "weighing_scale_list",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(ScaleListQuery),
    responses(
        (status = 200, description = "The company's scales not removed, by `name`, then `id`; each with its responsible's name (`null` when no longer a member) and when its last ticket arrived (`last_ticket_at`, `null` before the first)", body = ScaleListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `scale:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): WeighingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ScaleListQuery>,
) -> Result<Json<ScaleListBody>, UseCaseError> {
    let response = usecases
        .list_scales
        .handle(
            &actor,
            ListScalesRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(ScaleListBody {
        data: response
            .data
            .iter()
            .map(|scale| ScaleData::new(scale, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/scales/{id}",
    operation_id = "weighing_scale_get",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The scale's id")),
    responses(
        (status = 200, description = "The scale", body = ScaleBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `scale:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such scale in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ScaleBody>, UseCaseError> {
    let response = usecases
        .get_scale
        .handle(&actor, GetScaleRequest { id })
        .await?;
    Ok(Json(ScaleBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    patch,
    path = "/scales/{id}",
    operation_id = "weighing_scale_update",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The scale's id")),
    request_body(
        content = UpdateScaleBody,
        description = "Only the fields that change: the name and the responsible; any other field answers 400"
    ),
    responses(
        (status = 200, description = "The scale with the changes", body = ScaleBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `scale:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such scale in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another scale of the company has this name (`scale_name_in_use`), or it was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The new responsible is not the owner or a member with `ticket:read` (`invalid_responsible`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateScaleBody>,
) -> Result<Json<ScaleBody>, UseCaseError> {
    let response = usecases
        .update_scale
        .handle(
            &actor,
            UpdateScaleRequest {
                id,
                name: body.name,
                responsible_user_id: body.responsible_user_id,
            },
        )
        .await?;
    Ok(Json(ScaleBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    delete,
    path = "/scales/{id}",
    operation_id = "weighing_scale_remove",
    tag = "weighing",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The scale's id")),
    responses(
        (status = 200, description = "The scale, removed: it accepts no tickets; its tickets and aliases stay", body = ScaleBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `scale:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such scale in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The scale was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ScaleBody>, UseCaseError> {
    let response = usecases
        .remove_scale
        .handle(&actor, RemoveScaleRequest { id })
        .await?;
    Ok(Json(ScaleBody::new(&response.data, &response.labels)))
}

#[utoipa::path(
    post,
    path = "/scales/{id}/purge",
    operation_id = "weighing_scale_purge",
    tag = "weighing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The scale's id")),
    responses(
        (status = 200, description = "The scale as it was before being deleted for good, with its aliases, removed or not", body = ScaleBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner purges (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such scale in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "A ticket arrived at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The scale has tickets, removed or not (`scale_has_tickets`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ScaleBody>, UseCaseError> {
    let response = usecases
        .purge_scale
        .handle(&actor, PurgeScaleRequest { id })
        .await?;
    Ok(Json(ScaleBody::new(&response.data, &response.labels)))
}
