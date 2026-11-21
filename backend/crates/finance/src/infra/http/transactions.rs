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
use crate::application::usecases::transaction::get::GetTransactionRequest;
use crate::application::usecases::transaction::list::ListTransactionsRequest;
use crate::application::usecases::transaction::register::RegisterTransactionRequest;
use crate::application::usecases::transaction::remove::RemoveTransactionRequest;
use crate::enterprise::entities::Transaction;

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterTransactionBody {
    account_id: Uuid,
    #[schema(value_type = schemas::CashDirection, example = "out")]
    direction: String,
    amount: i64,
    occurred_on: NaiveDate,
    description: String,
    category_id: Uuid,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListTransactionsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    account_id: Option<Uuid>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    #[param(value_type = Option<schemas::CashDirection>)]
    direction: Option<String>,
    category_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TransactionData {
    id: Uuid,
    account_id: Uuid,
    #[schema(value_type = schemas::CashDirection)]
    direction: String,
    amount: i64,
    occurred_on: NaiveDate,
    description: String,
    #[schema(value_type = schemas::TransactionOrigin)]
    origin: String,
    origin_id: Option<Uuid>,
    category_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Transaction> for TransactionData {
    fn from(transaction: &Transaction) -> Self {
        Self {
            id: transaction.id(),
            account_id: transaction.account_id(),
            direction: transaction.direction().as_str().to_string(),
            amount: transaction.amount(),
            occurred_on: transaction.occurred_on(),
            description: transaction.description().to_string(),
            origin: transaction.origin().as_str().to_string(),
            origin_id: transaction.origin().origin_id(),
            category_id: transaction.category_id(),
            created_at: transaction.created_at(),
            deleted_at: transaction.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TransactionResponse {
    data: TransactionData,
}

impl TransactionResponse {
    fn of(transaction: &Transaction) -> ApiJson<Self> {
        ApiJson(Self {
            data: transaction.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TransactionListResponse {
    data: Vec<TransactionData>,
    meta: PageMeta,
}

#[utoipa::path(
    post, path = "/transactions", tag = "finance",
    request_body = RegisterTransactionBody,
    responses(
        (status = 201, description = "Lançamento registrado", body = TransactionResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Conta ou categoria não encontrada", body = ErrorBody),
        (status = 422, description = "Dados inválidos, `category_kind_mismatch` ou `transaction_before_opening`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterTransactionBody>,
) -> Result<(StatusCode, ApiJson<TransactionResponse>), UseCaseError> {
    let response = usecases
        .register_transaction
        .handle(
            &actor,
            RegisterTransactionRequest {
                account_id: body.account_id,
                direction: body.direction,
                amount: body.amount,
                occurred_on: body.occurred_on,
                description: body.description,
                category_id: body.category_id,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, TransactionResponse::of(&response.data)))
}

#[utoipa::path(
    get, path = "/transactions", tag = "finance",
    params(ListTransactionsQuery),
    responses(
        (status = 200, description = "Os lançamentos, do mais recente", body = TransactionListResponse),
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
    ApiQuery(query): ApiQuery<ListTransactionsQuery>,
) -> Result<ApiJson<TransactionListResponse>, UseCaseError> {
    let response = usecases
        .list_transactions
        .handle(
            &actor,
            ListTransactionsRequest {
                account_id: query.account_id,
                from: query.from,
                to: query.to,
                direction: query.direction,
                category_id: query.category_id,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(TransactionListResponse {
        data: response.data.iter().map(TransactionData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get, path = "/transactions/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id do lançamento")),
    responses(
        (status = 200, description = "O lançamento", body = TransactionResponse),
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
) -> Result<ApiJson<TransactionResponse>, UseCaseError> {
    let response = usecases
        .get_transaction
        .handle(&actor, GetTransactionRequest { id })
        .await?;
    Ok(TransactionResponse::of(&response.data))
}

#[utoipa::path(
    delete, path = "/transactions/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id do lançamento")),
    responses(
        (status = 200, description = "Lançamento removido (os dois lados, numa transferência)", body = TransactionResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "`transaction_from_settlement`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<TransactionResponse>, UseCaseError> {
    let response = usecases
        .remove_transaction
        .handle(&actor, RemoveTransactionRequest { id })
        .await?;
    Ok(TransactionResponse::of(&response.data))
}
