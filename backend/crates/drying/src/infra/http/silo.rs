use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::DryingState;
use super::dryer::NameListQuery;
use crate::application::usecases::silo::get::GetSiloRequest;
use crate::application::usecases::silo::list::ListSilosRequest;
use crate::application::usecases::silo::purge::PurgeSiloRequest;
use crate::application::usecases::silo::register::RegisterSiloRequest;
use crate::application::usecases::silo::remove::RemoveSiloRequest;
use crate::application::usecases::silo::update::UpdateSiloRequest;
use crate::enterprise::entities::silo::Silo;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterSiloBody {
    #[schema(example = "Silo 3")]
    name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateSiloBody {
    name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SiloData {
    id: Uuid,
    #[schema(example = "Silo 3")]
    name: String,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl SiloData {
    fn new(silo: &Silo) -> Self {
        Self {
            id: silo.id(),
            name: silo.name().to_string(),
            created_at: silo.created_at(),
            deleted_at: silo.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SiloBody {
    data: SiloData,
}

impl SiloBody {
    fn new(silo: &Silo) -> Self {
        Self {
            data: SiloData::new(silo),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SiloListBody {
    data: Vec<SiloData>,
    meta: PageMeta,
}

#[utoipa::path(
    post,
    path = "/silos",
    operation_id = "drying_silo_register",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterSiloBody,
    responses(
        (status = 201, description = "The silo registered", body = SiloBody),
        (status = 400, description = "Malformed request (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `dryer:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A silo with this name (`silo_name_in_use`)", body = ErrorBody),
        (status = 422, description = "A name missing, too long, or with a control character (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): DryingState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterSiloBody>,
) -> Result<(StatusCode, Json<SiloBody>), UseCaseError> {
    let response = usecases
        .register_silo
        .handle(&actor, RegisterSiloRequest { name: body.name })
        .await?;
    Ok((StatusCode::CREATED, Json(SiloBody::new(&response.data))))
}

#[utoipa::path(
    get,
    path = "/silos",
    operation_id = "drying_silo_list",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(NameListQuery),
    responses(
        (status = 200, description = "The silos not removed, by name", body = SiloListBody),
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
) -> Result<Json<SiloListBody>, UseCaseError> {
    let response = usecases
        .list_silos
        .handle(
            &actor,
            ListSilosRequest {
                search: query.search,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(SiloListBody {
        data: response.data.iter().map(SiloData::new).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/silos/{id}",
    operation_id = "drying_silo_get",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The silo's id")),
    responses(
        (status = 200, description = "The silo", body = SiloBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `dryer:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such silo not removed in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<SiloBody>, UseCaseError> {
    let response = usecases
        .get_silo
        .handle(&actor, GetSiloRequest { id })
        .await?;
    Ok(Json(SiloBody::new(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/silos/{id}",
    operation_id = "drying_silo_update",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The silo's id")),
    request_body(
        content = UpdateSiloBody,
        description = "Only the fields that change; any other field answers 400"
    ),
    responses(
        (status = 200, description = "The silo as saved", body = SiloBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `dryer:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such silo not removed in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A silo with this name (`silo_name_in_use`), or a change at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A name missing, too long, or with a control character (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateSiloBody>,
) -> Result<Json<SiloBody>, UseCaseError> {
    let response = usecases
        .update_silo
        .handle(
            &actor,
            UpdateSiloRequest {
                id,
                name: body.name,
            },
        )
        .await?;
    Ok(Json(SiloBody::new(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/silos/{id}",
    operation_id = "drying_silo_remove",
    tag = "drying",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The silo's id")),
    responses(
        (status = 200, description = "The silo removed: it leaves the lists and takes no new reading; its readings keep it", body = SiloBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `dryer:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such silo not removed in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<SiloBody>, UseCaseError> {
    let response = usecases
        .remove_silo
        .handle(&actor, RemoveSiloRequest { id })
        .await?;
    Ok(Json(SiloBody::new(&response.data)))
}

#[utoipa::path(
    post,
    path = "/silos/{id}/purge",
    operation_id = "drying_silo_purge",
    tag = "drying",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The silo's id")),
    responses(
        (status = 200, description = "The silo as it was before it was deleted for good", body = SiloBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such silo in the company, or the company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A reading used the silo (`silo_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): DryingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<SiloBody>, UseCaseError> {
    let response = usecases
        .purge_silo
        .handle(&actor, PurgeSiloRequest { id })
        .await?;
    Ok(Json(SiloBody::new(&response.data)))
}
