use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use chrono::{DateTime, FixedOffset, SubsecRound};
use chrono_tz::America::Sao_Paulo;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use utoipa::openapi::schema::{Object, ObjectBuilder, SchemaType, Type};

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

const LAYOUT_DESCRIPTION: &str = "O documento do painel, versão 1: formato e limites em docs/architecture/dashboard-contract.md, seção 6.3";

fn layout_schema() -> Object {
    ObjectBuilder::new()
        .description(Some(LAYOUT_DESCRIPTION))
        .build()
}

fn nullable_layout_schema() -> Object {
    ObjectBuilder::new()
        .schema_type(SchemaType::from_iter([Type::Object, Type::Null]))
        .description(Some(LAYOUT_DESCRIPTION))
        .build()
}

#[derive(Serialize, ToSchema)]
pub(crate) struct DashboardData {
    source: DashboardSource,
    #[schema(schema_with = nullable_layout_schema)]
    layout: Option<Value>,
    version: Option<i32>,
    #[schema(value_type = Option<String>, format = DateTime)]
    updated_at: Option<DateTime<FixedOffset>>,
}

impl From<&DashboardView> for DashboardData {
    fn from(view: &DashboardView) -> Self {
        Self {
            source: view.source.into(),
            layout: view.layout.as_ref().map(document::to_json),
            version: view.version,
            updated_at: view
                .updated_at
                .map(|at| at.with_timezone(&Sao_Paulo).fixed_offset().trunc_subsecs(0)),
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
    #[schema(schema_with = layout_schema)]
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

#[cfg(test)]
mod tests {
    use utoipa::PartialSchema;

    use super::*;

    #[test]
    fn the_layout_field_points_to_the_contract() {
        let data = serde_json::to_value(DashboardData::schema()).unwrap();
        let body = serde_json::to_value(SaveDashboardBody::schema()).unwrap();

        for schema in [&data, &body] {
            let layout = schema["properties"]["layout"]["description"]
                .as_str()
                .unwrap();
            assert!(layout.contains("dashboard-contract.md, seção 6.3"));
        }
        assert!(
            data["properties"]["layout"]["type"]
                .to_string()
                .contains("null")
        );
    }
}
