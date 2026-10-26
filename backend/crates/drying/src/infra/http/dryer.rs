use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::DryingState;
use crate::application::usecases::dryer::get::GetDryerRequest;
use crate::application::usecases::dryer::list::ListDryersRequest;
use crate::application::usecases::dryer::purge::PurgeDryerRequest;
use crate::application::usecases::dryer::register::RegisterDryerRequest;
use crate::application::usecases::dryer::remove::RemoveDryerRequest;
use crate::application::usecases::dryer::update::UpdateDryerRequest;
use crate::enterprise::entities::dryer::Dryer;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterDryerBody {
    #[schema(example = "Secador 1")]
    name: String,
    #[schema(example = json!(["Temperatura 1", "Temperatura 2", "Temperatura 3"]))]
    temperature_names: Option<[String; 3]>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateDryerBody {
    name: Option<String>,
    temperature_names: Option<[String; 3]>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DryerData {
    id: Uuid,
    #[schema(example = "Secador 1")]
    name: String,
    #[schema(example = json!(["Temperatura 1", "Temperatura 2", "Temperatura 3"]))]
    temperature_names: [String; 3],
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl DryerData {
    fn new(dryer: &Dryer) -> Self {
        Self {
            id: dryer.id(),
            name: dryer.name().to_string(),
            temperature_names: dryer.temperature_names().clone(),
            created_at: dryer.created_at(),
            deleted_at: dryer.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DryerBody {
    data: DryerData,
}

impl DryerBody {
    fn new(dryer: &Dryer) -> Self {
        Self {
            data: DryerData::new(dryer),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DryerListBody {
    data: Vec<DryerData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct NameListQuery {
    #[param(example = "secador")]
    pub(super) search: Option<String>,
    #[param(minimum = 1, example = 1)]
    pub(super) page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    pub(super) per_page: Option<u32>,
}

#[utoipa::path(
    post,
    path = "/dryers",
    operation_id = "drying_dryer_register",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = RegisterDryerBody,
        description = "`temperature_names` absent is \"Temperatura 1\", \"Temperatura 2\", \"Temperatura 3\""
    ),
    responses(
        (status = 201, description = "The dryer registered", body = DryerBody),
        (status = 400, description = "Malformed request (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `dryer:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A dryer with this name (`dryer_name_in_use`)", body = ErrorBody),
        (status = 422, description = "A name missing, too long, or with a control character (`invalid`, with `field` as `name` or `temperature_names.<index>`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): DryingState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterDryerBody>,
) -> Result<(StatusCode, Json<DryerBody>), UseCaseError> {
    let response = usecases
        .register_dryer
        .handle(
            &actor,
            RegisterDryerRequest {
                name: body.name,
                temperature_names: body.temperature_names,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, Json(DryerBody::new(&response.data))))
}

#[utoipa::path(
    get,
    path = "/dryers",
    operation_id = "drying_dryer_list",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(NameListQuery),
    responses(
        (status = 200, description = "The dryers not removed, by name", body = DryerListBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `dryer:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 422, description = "A bad page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): DryingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<NameListQuery>,
) -> Result<Json<DryerListBody>, UseCaseError> {
    let response = usecases
        .list_dryers
        .handle(
            &actor,
            ListDryersRequest {
                search: query.search,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(DryerListBody {
        data: response.data.iter().map(DryerData::new).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/dryers/{id}",
    operation_id = "drying_dryer_get",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The dryer's id")),
    responses(
        (status = 200, description = "The dryer", body = DryerBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `dryer:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such dryer not removed in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<DryerBody>, UseCaseError> {
    let response = usecases
        .get_dryer
        .handle(&actor, GetDryerRequest { id })
        .await?;
    Ok(Json(DryerBody::new(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/dryers/{id}",
    operation_id = "drying_dryer_update",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The dryer's id")),
    request_body(
        content = UpdateDryerBody,
        description = "Only the fields that change; any other field answers 400"
    ),
    responses(
        (status = 200, description = "The dryer as saved", body = DryerBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `dryer:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such dryer not removed in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A dryer with this name (`dryer_name_in_use`), or a change at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A name missing, too long, or with a control character (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateDryerBody>,
) -> Result<Json<DryerBody>, UseCaseError> {
    let response = usecases
        .update_dryer
        .handle(
            &actor,
            UpdateDryerRequest {
                id,
                name: body.name,
                temperature_names: body.temperature_names,
            },
        )
        .await?;
    Ok(Json(DryerBody::new(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/dryers/{id}",
    operation_id = "drying_dryer_remove",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The dryer's id")),
    responses(
        (status = 200, description = "The dryer removed: it leaves the lists and takes no new shift; its shifts keep it", body = DryerBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `dryer:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such dryer not removed in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<DryerBody>, UseCaseError> {
    let response = usecases
        .remove_dryer
        .handle(&actor, RemoveDryerRequest { id })
        .await?;
    Ok(Json(DryerBody::new(&response.data)))
}

#[utoipa::path(
    post,
    path = "/dryers/{id}/purge",
    operation_id = "drying_dryer_purge",
    tag = "drying",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The dryer's id")),
    responses(
        (status = 200, description = "The dryer as it was before it was deleted for good", body = DryerBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such dryer in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A shift used the dryer (`dryer_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<DryerBody>, UseCaseError> {
    let response = usecases
        .purge_dryer
        .handle(&actor, PurgeDryerRequest { id })
        .await?;
    Ok(Json(DryerBody::new(&response.data)))
}
