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
use super::titles::{InstallmentBody, installments};
use crate::application::usecases::input_purchase::get::GetInputPurchaseRequest;
use crate::application::usecases::input_purchase::list::ListInputPurchasesRequest;
use crate::application::usecases::input_purchase::register::{
    InputPurchaseItemFields, PaidFrom, RegisterInputPurchaseRequest,
};
use crate::enterprise::entities::InputPurchase;

#[derive(Serialize, Deserialize, ToSchema)]
pub(crate) struct InputPurchaseItemData {
    product_id: Uuid,
    quantity: i64,
    cost: i64,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct PaidFromBody {
    account_id: Uuid,
    settled_on: NaiveDate,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterInputPurchaseBody {
    supplier_id: Uuid,
    invoice_number: Option<String>,
    purchased_on: NaiveDate,
    category_id: Uuid,
    items: Vec<InputPurchaseItemData>,
    installments: Option<Vec<InstallmentBody>>,
    paid_from: Option<PaidFromBody>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListInputPurchasesQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    supplier_id: Option<Uuid>,
    product_id: Option<Uuid>,
    #[param(value_type = Option<schemas::InputPurchaseStatus>)]
    status: Option<String>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct InputPurchaseData {
    id: Uuid,
    supplier_id: Uuid,
    invoice_number: Option<String>,
    purchased_on: NaiveDate,
    category_id: Uuid,
    items: Vec<InputPurchaseItemData>,
    total: i64,
    #[schema(value_type = schemas::InputPurchaseStatus)]
    status: String,
    created_at: DateTime<Utc>,
}

impl From<&InputPurchase> for InputPurchaseData {
    fn from(purchase: &InputPurchase) -> Self {
        Self {
            id: purchase.id(),
            supplier_id: purchase.supplier_id(),
            invoice_number: purchase.invoice_number().map(str::to_string),
            purchased_on: purchase.purchased_on(),
            category_id: purchase.category_id(),
            items: purchase
                .items()
                .iter()
                .map(|i| InputPurchaseItemData {
                    product_id: i.product_id(),
                    quantity: i.quantity(),
                    cost: i.cost(),
                })
                .collect(),
            total: purchase.total(),
            status: purchase.status().as_str().to_string(),
            created_at: purchase.created_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct InputPurchaseResponse {
    data: InputPurchaseData,
}

impl InputPurchaseResponse {
    fn of(purchase: &InputPurchase) -> ApiJson<Self> {
        ApiJson(Self {
            data: purchase.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct InputPurchaseListResponse {
    data: Vec<InputPurchaseData>,
    meta: PageMeta,
}

#[utoipa::path(
    post, path = "/input-purchases", tag = "finance",
    request_body = RegisterInputPurchaseBody,
    responses(
        (status = 201, description = "Compra de insumos registrada, com o título a pagar; o estoque registra as entradas", body = InputPurchaseResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Fornecedor, produto, categoria ou conta não encontrado", body = ErrorBody),
        (status = 422, description = "Dados inválidos, `product_is_grain`, `category_kind_mismatch`, `installments_total_mismatch` ou `transaction_before_opening`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterInputPurchaseBody>,
) -> Result<(StatusCode, ApiJson<InputPurchaseResponse>), UseCaseError> {
    let response = usecases
        .register_input_purchase
        .handle(
            &actor,
            RegisterInputPurchaseRequest {
                supplier_id: body.supplier_id,
                invoice_number: body.invoice_number,
                purchased_on: body.purchased_on,
                category_id: body.category_id,
                items: body
                    .items
                    .into_iter()
                    .map(|i| InputPurchaseItemFields {
                        product_id: i.product_id,
                        quantity: i.quantity,
                        cost: i.cost,
                    })
                    .collect(),
                installments: body.installments.map(installments),
                paid_from: body.paid_from.map(|p| PaidFrom {
                    account_id: p.account_id,
                    settled_on: p.settled_on,
                }),
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        InputPurchaseResponse::of(&response.data),
    ))
}

#[utoipa::path(
    get, path = "/input-purchases", tag = "finance",
    params(ListInputPurchasesQuery),
    responses(
        (status = 200, description = "As compras de insumos, da mais recente", body = InputPurchaseListResponse),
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
    ApiQuery(query): ApiQuery<ListInputPurchasesQuery>,
) -> Result<ApiJson<InputPurchaseListResponse>, UseCaseError> {
    let response = usecases
        .list_input_purchases
        .handle(
            &actor,
            ListInputPurchasesRequest {
                supplier_id: query.supplier_id,
                product_id: query.product_id,
                status: query.status,
                from: query.from,
                to: query.to,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(InputPurchaseListResponse {
        data: response.data.iter().map(InputPurchaseData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get, path = "/input-purchases/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da compra de insumos")),
    responses(
        (status = 200, description = "A compra de insumos", body = InputPurchaseResponse),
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
) -> Result<ApiJson<InputPurchaseResponse>, UseCaseError> {
    let response = usecases
        .get_input_purchase
        .handle(&actor, GetInputPurchaseRequest { id })
        .await?;
    Ok(InputPurchaseResponse::of(&response.data))
}
