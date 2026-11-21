use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::State as WeighingState;
use crate::application::usecases::scale::get::GetScaleRequest;
use crate::application::usecases::scale::list::ListScalesRequest;
use crate::application::usecases::scale::purge::PurgeScaleRequest;
use crate::application::usecases::scale::register::RegisterScaleRequest;
use crate::application::usecases::scale::remove::RemoveScaleRequest;
use crate::application::usecases::scale::update::UpdateScaleRequest;
use crate::enterprise::entities::Scale;

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterScaleBody {
    name: String,
    responsible_user_id: Uuid,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateScaleBody {
    name: Option<String>,
    responsible_user_id: Option<Uuid>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListScalesQuery {
    page: Option<u32>,
    per_page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ScaleData {
    id: Uuid,
    name: String,
    responsible_user_id: Uuid,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Scale> for ScaleData {
    fn from(scale: &Scale) -> Self {
        Self {
            id: scale.id(),
            name: scale.name().to_string(),
            responsible_user_id: scale.responsible_user_id(),
            created_at: scale.created_at(),
            deleted_at: scale.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ScaleResponse {
    data: ScaleData,
}

impl ScaleResponse {
    fn of(scale: &Scale) -> ApiJson<Self> {
        ApiJson(Self { data: scale.into() })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ScaleListResponse {
    data: Vec<ScaleData>,
    meta: PageMeta,
}

#[utoipa::path(
    post,
    path = "/scales",
    tag = "weighing",
    request_body = RegisterScaleBody,
    responses(
        (status = 201, description = "Balança cadastrada", body = ScaleResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Módulo indisponível para a empresa", body = ErrorBody),
        (status = 422, description = "Dados inválidos, `name_in_use` ou `invalid_responsible`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): WeighingState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterScaleBody>,
) -> Result<(StatusCode, ApiJson<ScaleResponse>), UseCaseError> {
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
    Ok((StatusCode::CREATED, ScaleResponse::of(&response.data)))
}

#[utoipa::path(
    get,
    path = "/scales",
    tag = "weighing",
    params(ListScalesQuery),
    responses(
        (status = 200, description = "As balanças da empresa ativa, por nome", body = ScaleListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Módulo indisponível para a empresa", body = ErrorBody),
        (status = 422, description = "Paginação inválida", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list(
    State(usecases): WeighingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListScalesQuery>,
) -> Result<ApiJson<ScaleListResponse>, UseCaseError> {
    let response = usecases
        .list_scales
        .handle(
            &actor,
            ListScalesRequest {
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(ScaleListResponse {
        data: response.data.iter().map(ScaleData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/scales/{id}",
    tag = "weighing",
    params(("id" = Uuid, Path, description = "Id da balança")),
    responses(
        (status = 200, description = "A balança", body = ScaleResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<ScaleResponse>, UseCaseError> {
    let response = usecases
        .get_scale
        .handle(&actor, GetScaleRequest { id })
        .await?;
    Ok(ScaleResponse::of(&response.data))
}

#[utoipa::path(
    patch,
    path = "/scales/{id}",
    tag = "weighing",
    params(("id" = Uuid, Path, description = "Id da balança")),
    request_body = UpdateScaleBody,
    responses(
        (status = 200, description = "Balança alterada", body = ScaleResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 422, description = "Dados inválidos, `name_in_use` ou `invalid_responsible`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateScaleBody>,
) -> Result<ApiJson<ScaleResponse>, UseCaseError> {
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
    Ok(ScaleResponse::of(&response.data))
}

#[utoipa::path(
    delete,
    path = "/scales/{id}",
    tag = "weighing",
    params(("id" = Uuid, Path, description = "Id da balança")),
    responses(
        (status = 200, description = "Balança removida", body = ScaleResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<ScaleResponse>, UseCaseError> {
    let response = usecases
        .remove_scale
        .handle(&actor, RemoveScaleRequest { id })
        .await?;
    Ok(ScaleResponse::of(&response.data))
}

#[utoipa::path(
    post,
    path = "/scales/{id}/purge",
    tag = "weighing",
    params(("id" = Uuid, Path, description = "Id da balança")),
    responses(
        (status = 200, description = "Balança apagada, como estava", body = ScaleResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Só o dono", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 422, description = "`scale_has_tickets`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn purge(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<ScaleResponse>, UseCaseError> {
    let response = usecases
        .purge_scale
        .handle(&actor, PurgeScaleRequest { id })
        .await?;
    Ok(ScaleResponse::of(&response.data))
}
