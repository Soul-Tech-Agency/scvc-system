use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::usecases::category::get::{GetCategoryRequest, GetCategoryUseCase};
use crate::application::usecases::category::list::{ListCategoriesRequest, ListCategoriesUseCase};
use crate::application::usecases::category::register::{
    RegisterCategoryRequest, RegisterCategoryUseCase,
};
use crate::application::usecases::category::remove::{
    RemoveCategoryRequest, RemoveCategoryUseCase,
};
use crate::application::usecases::category::report::{
    CategoryReportRequest, CategoryReportUseCase,
};
use crate::application::usecases::category::update::{
    CategoryUpdateWarning, UpdateCategoryRequest, UpdateCategoryUseCase,
};
use crate::enterprise::entities::category::Category;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterCategoryBody {
    #[schema(example = "Fretes de insumos")]
    name: String,
    #[schema(example = "expense")]
    kind: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateCategoryBody {
    name: Option<String>,
    /// "Categoria de folha": its accounts' documents follow the Folha permission; only the owner, only on an expense category
    is_payroll: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryData {
    id: Uuid,
    name: String,
    #[schema(example = "expense")]
    kind: String,
    #[schema(required = true, example = "freight")]
    system_key: Option<String>,
    is_payroll: bool,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Category> for CategoryData {
    fn from(category: &Category) -> Self {
        Self {
            id: category.id(),
            name: category.name().to_string(),
            kind: category.kind().as_str().to_string(),
            system_key: category.system_key().map(|key| key.as_str().to_string()),
            is_payroll: category.is_payroll(),
            created_at: category.created_at(),
            deleted_at: category.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryBody {
    data: CategoryData,
}

/// #140 A16.7: the category's live payables with a live "Perdoado pelo credor"
#[derive(Debug, Serialize, ToSchema)]
pub struct ForgivenPayablesData {
    /// How many payables, 0 when none
    count: i64,
    /// The sum of their live forgiven amounts, in cents
    amount: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryDetailData {
    #[serde(flatten)]
    category: CategoryData,
    /// Only for an owner of the active company, `null` otherwise (#140 A16.7)
    #[schema(required = true)]
    forgiven_payables: Option<ForgivenPayablesData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryDetailBody {
    data: CategoryDetailData,
}

/// #140 A16.7: the category was turned payroll while holding forgiven payables. Informational:
/// the update is never refused
#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryUpdateWarningData {
    /// `forgiven_category_made_payroll`
    code: &'static str,
    /// The payables with a live "Perdoado pelo credor", after the update
    count: i64,
    /// The sum of their live forgiven amounts after the update, in cents
    amount: i64,
    /// The text to show, in pt-BR
    message: String,
}

impl From<CategoryUpdateWarning> for CategoryUpdateWarningData {
    fn from(warning: CategoryUpdateWarning) -> Self {
        Self {
            code: warning.code,
            count: warning.count,
            amount: warning.amount,
            message: warning.message,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryUpdateData {
    #[serde(flatten)]
    category: CategoryData,
    /// Always present, `[]` when none (#140 A16.7)
    warnings: Vec<CategoryUpdateWarningData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryUpdateBody {
    data: CategoryUpdateData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryListBody {
    data: Vec<CategoryData>,
    meta: PageMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryReportLineData {
    category_id: Uuid,
    category_name: String,
    #[schema(example = "expense")]
    kind: String,
    #[schema(required = true)]
    system_key: Option<String>,
    #[schema(example = 120_000)]
    due: i64,
    #[schema(example = 95_000)]
    done: i64,
    /// "Não cobrado": the live "Não cobrar" (receivables) and "Perdoado pelo credor" (payables)
    /// settled in the period on its titles; never inside `done` (#140)
    #[schema(example = 0)]
    not_charged: i64,
    /// The part of `done` paid with someone else's card that the company will not pay back
    /// (ADR 0053)
    #[schema(example = 0)]
    paid_by_other: i64,
    /// The part of `done` settled by an encontro de contas (ADR 0048 D10.3): no money moved
    #[schema(example = 0)]
    encontro_done: i64,
    /// "Estornado": what reversals took back in the period from its titles, in part or in full.
    /// `due` already leaves it out: show it, never deduct it from `due`
    #[schema(example = 0)]
    reversed: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryReportBody {
    data: Vec<CategoryReportLineData>,
    /// Only `true`, and only for the assistant: no figure holds the payroll
    #[serde(skip_serializing_if = "Option::is_none")]
    payroll_left_out: Option<bool>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CategoryListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "expense")]
    kind: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CategoryReportQuery {
    #[param(example = "2026-03-01")]
    from: NaiveDate,
    #[param(example = "2026-03-31")]
    to: NaiveDate,
}

#[utoipa::path(
    post,
    path = "/categories",
    operation_id = "finance_category_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterCategoryBody,
    responses(
        (status = 201, description = "The category", body = CategoryBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `category:create` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "Another category of the company has this name (`category_name_in_use`), or one was registered at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterCategoryBody>,
) -> Result<(StatusCode, Json<CategoryBody>), UseCaseError> {
    let response = RegisterCategoryUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            RegisterCategoryRequest {
                name: body.name,
                kind: body.kind,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(CategoryBody {
            data: CategoryData::from(&response.data),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/categories",
    operation_id = "finance_category_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(CategoryListQuery),
    responses(
        (status = 200, description = "The company's categories not removed, by kind, then name; the first read creates the system categories and the suggestions. Who sees the bills and not each person's pay doesn't get the payroll ones (`is_payroll`), nor finds them by id, unless they have `employee_payment:create`: then show those only when registering a payment to an employee, since any other record refuses them as unknown", body = CategoryListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `category:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or kind (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<CategoryListQuery>,
) -> Result<Json<CategoryListBody>, UseCaseError> {
    let response = ListCategoriesUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            ListCategoriesRequest {
                page: query.page,
                per_page: query.per_page,
                kind: query.kind,
            },
        )
        .await?;
    Ok(Json(CategoryListBody {
        data: response.data.iter().map(CategoryData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/categories/{id}",
    operation_id = "finance_category_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The category's id")),
    responses(
        (status = 200, description = "The category, with `forgiven_payables` (its live payables with a live \"Perdoado pelo credor\": `count` and the forgiven `amount`, `{0,0}` when none; `null` unless the caller is an owner)", body = CategoryDetailBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `category:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such category in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<CategoryDetailBody>, UseCaseError> {
    let response = GetCategoryUseCase::new(finance.repositories.clone())
        .handle(&actor, GetCategoryRequest { id })
        .await?;
    Ok(Json(CategoryDetailBody {
        data: CategoryDetailData {
            category: CategoryData::from(&response.data),
            forgiven_payables: response
                .forgiven_payables
                .map(|forgiven| ForgivenPayablesData {
                    count: forgiven.count,
                    amount: forgiven.amount,
                }),
        },
    }))
}

#[utoipa::path(
    patch,
    path = "/categories/{id}",
    operation_id = "finance_category_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The category's id")),
    request_body(content = UpdateCategoryBody, description = "Only the name and, for the owner, `is_payroll` (an expense category only) change; any other field answers 400"),
    responses(
        (status = 200, description = "The category with the changes, and `warnings` (always present, `[]` when none): `forgiven_category_made_payroll` when `is_payroll` went on while the category holds payables with a live \"Perdoado pelo credor\", with their `count`, the forgiven `amount` and the `message` to show; never refused (#140 A16.7)", body = CategoryUpdateBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `category:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such category in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another category has this name (`category_name_in_use`), or it was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid name (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateCategoryBody>,
) -> Result<Json<CategoryUpdateBody>, UseCaseError> {
    let response = UpdateCategoryUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            UpdateCategoryRequest {
                id,
                name: body.name,
                is_payroll: body.is_payroll,
            },
        )
        .await?;
    Ok(Json(CategoryUpdateBody {
        data: CategoryUpdateData {
            category: CategoryData::from(&response.data),
            warnings: response.warnings.into_iter().map(Into::into).collect(),
        },
    }))
}

#[utoipa::path(
    delete,
    path = "/categories/{id}",
    operation_id = "finance_category_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The category's id")),
    responses(
        (status = 200, description = "The category, removed", body = CategoryBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `category:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such category in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "A title or transaction took it at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A system category (`system_category`), or one a title or transaction not removed uses (`category_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<CategoryBody>, UseCaseError> {
    let response = RemoveCategoryUseCase::new(finance.repositories.clone())
        .handle(&actor, RemoveCategoryRequest { id })
        .await?;
    Ok(Json(CategoryBody {
        data: CategoryData::from(&response.data),
    }))
}

#[utoipa::path(
    get,
    path = "/finance/reports/categories",
    operation_id = "finance_category_report",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(CategoryReportQuery),
    responses(
        (status = 200, description = "Every category not removed, by kind, then name: `due`, the installments of its titles due in the period, less what a reversal took from them; `done`, what was settled in the period on its titles (amount + interest − discount) plus its manual transactions in the period, never a \"Não cobrar\"; `not_charged`, the live \"Não cobrado\" and \"Perdoado pelo credor\" settled in the period on its titles; `paid_by_other`, the part of `done` paid with someone else's card and not paid back; `reversed`, what reversals took back in the period from its titles, already out of `due`. For the assistant, a period that isn't whole months already ended has no payroll (then `payroll_left_out` is `true`): neither its categories nor an employee's pay in another one", body = CategoryReportBody),
        (status = 400, description = "Malformed query or a missing date (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `finance_report:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "The period ends before it starts (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn report(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<CategoryReportQuery>,
) -> Result<Json<CategoryReportBody>, UseCaseError> {
    let response = CategoryReportUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            CategoryReportRequest {
                from: query.from,
                to: query.to,
            },
        )
        .await?;
    Ok(Json(CategoryReportBody {
        data: response
            .data
            .iter()
            .map(|line| CategoryReportLineData {
                category_id: line.category.id(),
                category_name: line.category.name().to_string(),
                kind: line.category.kind().as_str().to_string(),
                system_key: line
                    .category
                    .system_key()
                    .map(|key| key.as_str().to_string()),
                due: line.due,
                done: line.done,
                not_charged: line.not_charged,
                paid_by_other: line.paid_by_other,
                encontro_done: line.encontro_done,
                reversed: line.reversed,
            })
            .collect(),
        payroll_left_out: response.payroll_left_out.then_some(true),
    }))
}
