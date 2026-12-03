use axum::extract::State;
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderName, StatusCode};
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::State as FinanceState;
use super::schemas;
use crate::application::repositories::{DueBuckets, DueTotals};
use crate::application::usecases::title::InstallmentFields;
use crate::application::usecases::title::get::GetTitleRequest;
use crate::application::usecases::title::list::ListTitlesRequest;
use crate::application::usecases::title::purge::PurgeTitleRequest;
use crate::application::usecases::title::register::RegisterTitleRequest;
use crate::application::usecases::title::remove::RemoveTitleRequest;
use crate::application::usecases::title::summary::{SummarizeTitlesRequest, TitleSummary};
use crate::application::usecases::title::update::UpdateTitleRequest;
use crate::enterprise::entities::Title;
use crate::enterprise::value_objects::brasilia;

#[derive(Deserialize, ToSchema)]
pub(crate) struct InstallmentBody {
    pub(crate) due_on: NaiveDate,
    pub(crate) amount: i64,
}

pub(crate) fn installments(body: Vec<InstallmentBody>) -> Vec<InstallmentFields> {
    body.into_iter()
        .map(|i| InstallmentFields {
            due_on: i.due_on,
            amount: i.amount,
        })
        .collect()
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterTitleBody {
    #[schema(value_type = schemas::TitleKind, example = "payable")]
    kind: String,
    partner_id: Uuid,
    description: String,
    category_id: Uuid,
    installments: Vec<InstallmentBody>,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateTitleBody {
    description: Option<String>,
    category_id: Option<Uuid>,
    installments: Option<Vec<InstallmentBody>>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListTitlesQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    #[param(value_type = Option<schemas::TitleKind>)]
    kind: Option<String>,
    partner_id: Option<Uuid>,
    category_id: Option<Uuid>,
    #[param(value_type = Option<schemas::TitleStatusFilter>)]
    status: Option<String>,
    due_from: Option<NaiveDate>,
    due_to: Option<NaiveDate>,
    #[param(value_type = Option<schemas::TitleOrigin>)]
    origin: Option<String>,
    origin_id: Option<Uuid>,
    #[param(value_type = Option<String>, example = "0193a1b2-0000-7000-8000-000000000001,0193a1b2-0000-7000-8000-000000000002")]
    ids: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct InstallmentData {
    number: i16,
    due_on: NaiveDate,
    amount: i64,
    settled: i64,
    #[schema(value_type = schemas::InstallmentStatus)]
    status: String,
    overdue: bool,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TitleData {
    id: Uuid,
    #[schema(value_type = schemas::TitleKind)]
    kind: String,
    partner_id: Uuid,
    description: String,
    category_id: Uuid,
    #[schema(value_type = schemas::TitleOrigin)]
    origin: String,
    origin_id: Option<Uuid>,
    amount: i64,
    installments: Vec<InstallmentData>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Title> for TitleData {
    fn from(title: &Title) -> Self {
        let today = brasilia::today();
        Self {
            id: title.id(),
            kind: title.kind().as_str().to_string(),
            partner_id: title.partner_id(),
            description: title.description().to_string(),
            category_id: title.category_id(),
            origin: title.origin().as_str().to_string(),
            origin_id: title.origin().origin_id(),
            amount: title.amount(),
            installments: title
                .installments()
                .iter()
                .map(|i| InstallmentData {
                    number: i.number(),
                    due_on: i.due_on(),
                    amount: i.amount(),
                    settled: i.settled(),
                    status: i.status().as_str().to_string(),
                    overdue: i.overdue(today),
                })
                .collect(),
            created_at: title.created_at(),
            deleted_at: title.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TitleResponse {
    data: TitleData,
}

impl TitleResponse {
    fn of(title: &Title) -> ApiJson<Self> {
        ApiJson(Self { data: title.into() })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TitleListResponse {
    data: Vec<TitleData>,
    meta: PageMeta,
}

#[utoipa::path(
    post, path = "/titles", tag = "finance",
    request_body = RegisterTitleBody,
    responses(
        (status = 201, description = "Título cadastrado", body = TitleResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Parceiro ou categoria não encontrado", body = ErrorBody),
        (status = 422, description = "Dados inválidos ou `category_kind_mismatch`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterTitleBody>,
) -> Result<(StatusCode, ApiJson<TitleResponse>), UseCaseError> {
    let response = usecases
        .register_title
        .handle(
            &actor,
            RegisterTitleRequest {
                kind: body.kind,
                partner_id: body.partner_id,
                description: body.description,
                category_id: body.category_id,
                installments: installments(body.installments),
            },
        )
        .await?;
    Ok((StatusCode::CREATED, TitleResponse::of(&response.data)))
}

#[utoipa::path(
    get, path = "/titles", tag = "finance",
    params(ListTitlesQuery),
    responses(
        (status = 200, description = "Os títulos não excluídos, pelo próximo vencimento em aberto; `ids` (até 100, separados por vírgula) restringe a esses títulos", body = TitleListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Filtro ou paginação inválida", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list(
    State(usecases): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListTitlesQuery>,
) -> Result<ApiJson<TitleListResponse>, UseCaseError> {
    let response = usecases
        .list_titles
        .handle(
            &actor,
            ListTitlesRequest {
                kind: query.kind,
                partner_id: query.partner_id,
                category_id: query.category_id,
                status: query.status,
                due_from: query.due_from,
                due_to: query.due_to,
                origin: query.origin,
                origin_id: query.origin_id,
                ids: query.ids,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(TitleListResponse {
        data: response.data.iter().map(TitleData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get, path = "/titles/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id do título")),
    responses(
        (status = 200, description = "O título", body = TitleResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<TitleResponse>, UseCaseError> {
    let response = usecases
        .get_title
        .handle(&actor, GetTitleRequest { id })
        .await?;
    Ok(TitleResponse::of(&response.data))
}

#[utoipa::path(
    patch, path = "/titles/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id do título")),
    request_body = UpdateTitleBody,
    responses(
        (status = 200, description = "Título alterado", body = TitleResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Título ou categoria não encontrado", body = ErrorBody),
        (status = 409, description = "O título mudou nesse meio-tempo", body = ErrorBody),
        (status = 422, description = "Dados inválidos, `category_kind_mismatch`, `title_has_settlements` ou `title_total_fixed`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateTitleBody>,
) -> Result<ApiJson<TitleResponse>, UseCaseError> {
    let response = usecases
        .update_title
        .handle(
            &actor,
            UpdateTitleRequest {
                id,
                description: body.description,
                category_id: body.category_id,
                installments: body.installments.map(installments),
            },
        )
        .await?;
    Ok(TitleResponse::of(&response.data))
}

#[utoipa::path(
    delete, path = "/titles/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id do título")),
    responses(
        (status = 200, description = "Título removido", body = TitleResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "O título mudou nesse meio-tempo", body = ErrorBody),
        (status = 422, description = "`title_generated` ou `title_has_settlements`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<TitleResponse>, UseCaseError> {
    let response = usecases
        .remove_title
        .handle(&actor, RemoveTitleRequest { id })
        .await?;
    Ok(TitleResponse::of(&response.data))
}

#[utoipa::path(
    post, path = "/titles/{id}/purge", tag = "finance",
    params(("id" = Uuid, Path, description = "Id do título")),
    responses(
        (status = 200, description = "Título apagado", body = TitleResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Só o dono", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "O título mudou nesse meio-tempo", body = ErrorBody),
        (status = 422, description = "`title_generated` ou `title_has_settlements`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn purge(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<TitleResponse>, UseCaseError> {
    let response = usecases
        .purge_title
        .handle(&actor, PurgeTitleRequest { id })
        .await?;
    Ok(TitleResponse::of(&response.data))
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use utoipa::IntoParams;

    use super::*;

    #[test]
    fn the_list_documents_origin_id_and_the_enum_filters() {
        let params = serde_json::to_value(ListTitlesQuery::into_params(|| None)).unwrap();
        let schema_of = |name: &str| {
            params
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["name"] == json!(name))
                .unwrap()["schema"]
                .to_string()
        };

        assert!(schema_of("origin_id").contains("uuid"));
        assert!(schema_of("origin").contains("TitleOrigin"));
        assert!(schema_of("status").contains("TitleStatusFilter"));
        assert!(schema_of("kind").contains("TitleKind"));
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct DueTotalsData {
    count: i64,
    amount: i64,
}

impl From<DueTotals> for DueTotalsData {
    fn from(totals: DueTotals) -> Self {
        Self {
            count: totals.count,
            amount: totals.amount,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct DueBucketsData {
    overdue: DueTotalsData,
    due_today: DueTotalsData,
    next_7_days: DueTotalsData,
}

impl From<DueBuckets> for DueBucketsData {
    fn from(buckets: DueBuckets) -> Self {
        Self {
            overdue: buckets.overdue.into(),
            due_today: buckets.due_today.into(),
            next_7_days: buckets.next_7_days.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TitleSummaryData {
    date: NaiveDate,
    as_of: DateTime<FixedOffset>,
    payable: DueBucketsData,
    receivable: DueBucketsData,
}

impl From<TitleSummary> for TitleSummaryData {
    fn from(summary: TitleSummary) -> Self {
        Self {
            date: summary.date,
            as_of: summary.as_of.with_timezone(&Sao_Paulo).fixed_offset(),
            payable: summary.totals.payable.into(),
            receivable: summary.totals.receivable.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TitleSummaryResponse {
    data: TitleSummaryData,
}

#[utoipa::path(
    get, path = "/titles/summary", tag = "finance",
    responses(
        (status = 200, description = "Totais das parcelas em aberto de títulos não excluídos, a pagar e a receber: vencidas, que vencem hoje e nos próximos 7 dias (quantidade e valor ainda devido, em centavos); `date` é hoje em Brasília e `as_of` a hora da leitura", body = TitleSummaryResponse,
            headers(("Cache-Control" = String, description = "no-store"))),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn summary(
    State(usecases): FinanceState,
    actor: Actor,
) -> Result<
    (
        [(HeaderName, &'static str); 1],
        ApiJson<TitleSummaryResponse>,
    ),
    UseCaseError,
> {
    let response = usecases
        .summarize_titles
        .handle(&actor, SummarizeTitlesRequest)
        .await?;
    Ok((
        [(CACHE_CONTROL, "no-store")],
        ApiJson(TitleSummaryResponse {
            data: response.data.into(),
        }),
    ))
}
