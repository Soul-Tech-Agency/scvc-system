use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::State as FinanceState;
use super::schemas;
use crate::application::usecases::category::get::GetCategoryRequest;
use crate::application::usecases::category::list::ListCategoriesRequest;
use crate::application::usecases::category::register::RegisterCategoryRequest;
use crate::application::usecases::category::remove::RemoveCategoryRequest;
use crate::application::usecases::category::report::CategoryReportRequest;
use crate::application::usecases::category::update::UpdateCategoryRequest;
use crate::enterprise::entities::Category;

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterCategoryBody {
    name: String,
    #[schema(value_type = schemas::CategoryKind, example = "expense")]
    kind: String,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateCategoryBody {
    name: String,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListCategoriesQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    #[param(value_type = Option<schemas::CategoryKind>)]
    kind: Option<String>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ReportQuery {
    from: NaiveDate,
    to: NaiveDate,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct CategoryData {
    id: Uuid,
    name: String,
    #[schema(value_type = schemas::CategoryKind)]
    kind: String,
    system_key: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Category> for CategoryData {
    fn from(category: &Category) -> Self {
        Self {
            id: category.id(),
            name: category.name().to_string(),
            kind: category.kind().as_str().to_string(),
            system_key: category.system_key().map(|k| k.as_str().to_string()),
            created_at: category.created_at(),
            deleted_at: category.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct CategoryResponse {
    data: CategoryData,
}

impl CategoryResponse {
    fn of(category: &Category) -> ApiJson<Self> {
        ApiJson(Self {
            data: category.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct CategoryListResponse {
    data: Vec<CategoryData>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct CategoryTotalsData {
    category: CategoryData,
    due: i64,
    done: i64,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct CategoryReportResponse {
    data: Vec<CategoryTotalsData>,
}

#[utoipa::path(
    post, path = "/categories", tag = "finance",
    request_body = RegisterCategoryBody,
    responses(
        (status = 201, description = "Categoria cadastrada", body = CategoryResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Dados inválidos ou `name_in_use`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterCategoryBody>,
) -> Result<(StatusCode, ApiJson<CategoryResponse>), UseCaseError> {
    let response = usecases
        .register_category
        .handle(
            &actor,
            RegisterCategoryRequest {
                name: body.name,
                kind: body.kind,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, CategoryResponse::of(&response.data)))
}

#[utoipa::path(
    get, path = "/categories", tag = "finance",
    params(ListCategoriesQuery),
    responses(
        (status = 200, description = "As categorias, por tipo e nome", body = CategoryListResponse),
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
    ApiQuery(query): ApiQuery<ListCategoriesQuery>,
) -> Result<ApiJson<CategoryListResponse>, UseCaseError> {
    let response = usecases
        .list_categories
        .handle(
            &actor,
            ListCategoriesRequest {
                kind: query.kind,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(CategoryListResponse {
        data: response.data.iter().map(CategoryData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get, path = "/categories/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da categoria")),
    responses(
        (status = 200, description = "A categoria", body = CategoryResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<CategoryResponse>, UseCaseError> {
    let response = usecases
        .get_category
        .handle(&actor, GetCategoryRequest { id })
        .await?;
    Ok(CategoryResponse::of(&response.data))
}

#[utoipa::path(
    patch, path = "/categories/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da categoria")),
    request_body = UpdateCategoryBody,
    responses(
        (status = 200, description = "Categoria renomeada", body = CategoryResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 422, description = "Dados inválidos ou `name_in_use`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateCategoryBody>,
) -> Result<ApiJson<CategoryResponse>, UseCaseError> {
    let response = usecases
        .update_category
        .handle(
            &actor,
            UpdateCategoryRequest {
                id,
                name: body.name,
            },
        )
        .await?;
    Ok(CategoryResponse::of(&response.data))
}

#[utoipa::path(
    delete, path = "/categories/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da categoria")),
    responses(
        (status = 200, description = "Categoria removida", body = CategoryResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 422, description = "`system_category` ou `category_in_use`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<CategoryResponse>, UseCaseError> {
    let response = usecases
        .remove_category
        .handle(&actor, RemoveCategoryRequest { id })
        .await?;
    Ok(CategoryResponse::of(&response.data))
}

#[utoipa::path(
    get, path = "/finance/reports/categories", tag = "finance",
    params(ReportQuery),
    responses(
        (status = 200, description = "Por categoria, o que vence e o que foi feito no período", body = CategoryReportResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Período inválido", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn report(
    State(usecases): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ReportQuery>,
) -> Result<ApiJson<CategoryReportResponse>, UseCaseError> {
    let response = usecases
        .category_report
        .handle(
            &actor,
            CategoryReportRequest {
                from: query.from,
                to: query.to,
            },
        )
        .await?;
    Ok(ApiJson(CategoryReportResponse {
        data: response
            .data
            .iter()
            .map(|t| CategoryTotalsData {
                category: (&t.category).into(),
                due: t.due,
                done: t.done,
            })
            .collect(),
    }))
}
