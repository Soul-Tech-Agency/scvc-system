use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;

use super::State as DashboardState;
use crate::application::document;
use crate::application::usecases::DashboardView;
use crate::application::usecases::company_layout::get::GetCompanyDashboardRequest;
use crate::application::usecases::company_layout::reset::ResetCompanyDashboardRequest;
use crate::application::usecases::company_layout::save::SaveCompanyDashboardRequest;
use crate::application::usecases::layout::get::GetDashboardRequest;
use crate::application::usecases::layout::reset::ResetDashboardRequest;
use crate::application::usecases::layout::save::SaveDashboardRequest;
use crate::enterprise::value_objects::Source;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DashboardSource {
    Member,
    Company,
    None,
}

impl From<Source> for DashboardSource {
    fn from(source: Source) -> Self {
        match source {
            Source::Member => Self::Member,
            Source::Company => Self::Company,
            Source::None => Self::None,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct DashboardData {
    source: DashboardSource,
    #[schema(value_type = Option<Object>)]
    layout: Option<Value>,
    version: Option<i32>,
    updated_at: Option<DateTime<Utc>>,
}

impl From<&DashboardView> for DashboardData {
    fn from(view: &DashboardView) -> Self {
        Self {
            source: view.source.into(),
            layout: view.layout.as_ref().map(document::to_json),
            version: view.version,
            updated_at: view.updated_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct DashboardResponse {
    data: DashboardData,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SaveDashboardBody {
    #[schema(value_type = Object)]
    layout: Value,
    #[serde(default)]
    version: Option<i32>,
}

fn respond(view: &DashboardView) -> impl IntoResponse + use<> {
    (
        [(header::CACHE_CONTROL, "no-store")],
        ApiJson(DashboardResponse {
            data: DashboardData::from(view),
        }),
    )
}

#[utoipa::path(
    get,
    path = "/dashboard",
    tag = "dashboard",
    responses(
        (status = 200, description = "O painel do membro na empresa ativa (`member`), senão o padrão da empresa (`company`), senão `none` com `layout` nulo: o frontend mostra o seu padrão embutido", body = DashboardResponse),
        (status = 400, description = "Nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Chave de integração: painéis são só para pessoas", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn get(
    State(usecases): DashboardState,
    actor: Actor,
) -> Result<impl IntoResponse, UseCaseError> {
    let response = usecases.get.handle(&actor, GetDashboardRequest).await?;
    Ok(respond(&response.data))
}

#[utoipa::path(
    put,
    path = "/dashboard",
    tag = "dashboard",
    request_body = SaveDashboardBody,
    responses(
        (status = 200, description = "O painel salvo do membro. `version` nulo cria a cópia do membro; `version` n substitui a cópia nessa versão", body = DashboardResponse),
        (status = 400, description = "Requisição inválida, corpo acima de 64 KiB ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Chave de integração: painéis são só para pessoas", body = ErrorBody),
        (status = 409, description = "`dashboard_changed`: o painel foi alterado em outra janela; nada foi gravado", body = ErrorBody),
        (status = 422, description = "Painel inválido (campo `layout`)", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn save(
    State(usecases): DashboardState,
    actor: Actor,
    ApiJson(body): ApiJson<SaveDashboardBody>,
) -> Result<impl IntoResponse, UseCaseError> {
    let response = usecases
        .save
        .handle(
            &actor,
            SaveDashboardRequest {
                layout: body.layout,
                version: body.version,
            },
        )
        .await?;
    Ok(respond(&response.data))
}

#[utoipa::path(
    delete,
    path = "/dashboard",
    tag = "dashboard",
    responses(
        (status = 200, description = "Restaurar padrão: apaga a cópia do membro e devolve o que `GET /dashboard` passa a devolver", body = DashboardResponse),
        (status = 400, description = "Nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Chave de integração: painéis são só para pessoas", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn reset(
    State(usecases): DashboardState,
    actor: Actor,
) -> Result<impl IntoResponse, UseCaseError> {
    let response = usecases.reset.handle(&actor, ResetDashboardRequest).await?;
    Ok(respond(&response.data))
}

#[utoipa::path(
    get,
    path = "/dashboard/default",
    tag = "dashboard",
    responses(
        (status = 200, description = "O painel padrão da empresa (`company`), ou `none`", body = DashboardResponse),
        (status = 400, description = "Nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Só o dono da empresa", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn get_default(
    State(usecases): DashboardState,
    actor: Actor,
) -> Result<impl IntoResponse, UseCaseError> {
    let response = usecases
        .get_default
        .handle(&actor, GetCompanyDashboardRequest)
        .await?;
    Ok(respond(&response.data))
}

#[utoipa::path(
    put,
    path = "/dashboard/default",
    tag = "dashboard",
    request_body = SaveDashboardBody,
    responses(
        (status = 200, description = "O painel padrão salvo, com a mesma regra de versão de `PUT /dashboard`", body = DashboardResponse),
        (status = 400, description = "Requisição inválida, corpo acima de 64 KiB ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Só o dono da empresa", body = ErrorBody),
        (status = 409, description = "`dashboard_changed`: o painel foi alterado em outra janela; nada foi gravado", body = ErrorBody),
        (status = 422, description = "Painel inválido (campo `layout`)", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn save_default(
    State(usecases): DashboardState,
    actor: Actor,
    ApiJson(body): ApiJson<SaveDashboardBody>,
) -> Result<impl IntoResponse, UseCaseError> {
    let response = usecases
        .save_default
        .handle(
            &actor,
            SaveCompanyDashboardRequest {
                layout: body.layout,
                version: body.version,
            },
        )
        .await?;
    Ok(respond(&response.data))
}

#[utoipa::path(
    delete,
    path = "/dashboard/default",
    tag = "dashboard",
    responses(
        (status = 200, description = "Apaga o padrão da empresa; os membros sem cópia própria voltam ao padrão embutido do frontend", body = DashboardResponse),
        (status = 400, description = "Nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Só o dono da empresa", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn reset_default(
    State(usecases): DashboardState,
    actor: Actor,
) -> Result<impl IntoResponse, UseCaseError> {
    let response = usecases
        .reset_default
        .handle(&actor, ResetCompanyDashboardRequest)
        .await?;
    Ok(respond(&response.data))
}
