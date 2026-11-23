use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::transactions::TransactionData;
use super::{State as FinanceState, nullable, schemas};
use crate::application::repositories::AccountView;
use crate::application::usecases::account::BankFields;
use crate::application::usecases::account::get::GetAccountRequest;
use crate::application::usecases::account::list::ListAccountsRequest;
use crate::application::usecases::account::purge::PurgeAccountRequest;
use crate::application::usecases::account::register::RegisterAccountRequest;
use crate::application::usecases::account::remove::RemoveAccountRequest;
use crate::application::usecases::account::transfer::TransferBetweenAccountsRequest;
use crate::application::usecases::account::update::UpdateAccountRequest;

#[derive(Serialize, Deserialize, ToSchema)]
pub(crate) struct BankData {
    bank_code: String,
    branch: String,
    number: String,
}

impl From<BankData> for BankFields {
    fn from(bank: BankData) -> Self {
        Self {
            bank_code: bank.bank_code,
            branch: bank.branch,
            number: bank.number,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterAccountBody {
    name: String,
    #[schema(value_type = schemas::AccountKind, example = "bank")]
    kind: String,
    bank: Option<BankData>,
    opening_balance: i64,
    opening_on: NaiveDate,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdateAccountBody {
    name: Option<String>,
    #[schema(value_type = Option<schemas::AccountKind>)]
    kind: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    #[schema(nullable)]
    bank: Option<Option<BankData>>,
    opening_balance: Option<i64>,
    opening_on: Option<NaiveDate>,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct TransferBody {
    to_account_id: Uuid,
    amount: i64,
    occurred_on: NaiveDate,
    description: String,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListAccountsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct AccountData {
    id: Uuid,
    name: String,
    #[schema(value_type = schemas::AccountKind)]
    kind: String,
    bank: Option<BankData>,
    opening_balance: i64,
    opening_on: NaiveDate,
    balance: i64,
    has_transactions: bool,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&AccountView> for AccountData {
    fn from(view: &AccountView) -> Self {
        let account = &view.account;
        Self {
            id: account.id(),
            name: account.name().to_string(),
            kind: account.kind().as_str().to_string(),
            bank: account.bank().map(|b| BankData {
                bank_code: b.bank_code().to_string(),
                branch: b.branch().to_string(),
                number: b.number().to_string(),
            }),
            opening_balance: account.opening_balance(),
            opening_on: account.opening_on(),
            balance: view.balance,
            has_transactions: view.has_transactions,
            created_at: account.created_at(),
            deleted_at: account.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct AccountResponse {
    data: AccountData,
}

impl AccountResponse {
    fn of(view: &AccountView) -> ApiJson<Self> {
        ApiJson(Self { data: view.into() })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct AccountListResponse {
    data: Vec<AccountData>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TransferResponse {
    data: Vec<TransactionData>,
}

#[utoipa::path(
    post, path = "/accounts", tag = "finance",
    request_body = RegisterAccountBody,
    responses(
        (status = 201, description = "Conta cadastrada", body = AccountResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos ou `name_in_use`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterAccountBody>,
) -> Result<(StatusCode, ApiJson<AccountResponse>), UseCaseError> {
    let response = usecases
        .register_account
        .handle(
            &actor,
            RegisterAccountRequest {
                name: body.name,
                kind: body.kind,
                bank: body.bank.map(Into::into),
                opening_balance: body.opening_balance,
                opening_on: body.opening_on,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, AccountResponse::of(&response.data)))
}

#[utoipa::path(
    get, path = "/accounts", tag = "finance",
    params(ListAccountsQuery),
    responses(
        (status = 200, description = "As contas, por nome, com o saldo", body = AccountListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Paginação inválida", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list(
    State(usecases): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListAccountsQuery>,
) -> Result<ApiJson<AccountListResponse>, UseCaseError> {
    let response = usecases
        .list_accounts
        .handle(
            &actor,
            ListAccountsRequest {
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(AccountListResponse {
        data: response.data.iter().map(AccountData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get, path = "/accounts/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da conta")),
    responses(
        (status = 200, description = "A conta, com o saldo", body = AccountResponse),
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
) -> Result<ApiJson<AccountResponse>, UseCaseError> {
    let response = usecases
        .get_account
        .handle(&actor, GetAccountRequest { id })
        .await?;
    Ok(AccountResponse::of(&response.data))
}

#[utoipa::path(
    patch, path = "/accounts/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da conta")),
    request_body = UpdateAccountBody,
    responses(
        (status = 200, description = "Conta alterada", body = AccountResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos, `name_in_use` ou `account_has_transactions`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateAccountBody>,
) -> Result<ApiJson<AccountResponse>, UseCaseError> {
    let response = usecases
        .update_account
        .handle(
            &actor,
            UpdateAccountRequest {
                id,
                name: body.name,
                kind: body.kind,
                bank: body.bank.map(|bank| bank.map(Into::into)),
                opening_balance: body.opening_balance,
                opening_on: body.opening_on,
            },
        )
        .await?;
    Ok(AccountResponse::of(&response.data))
}

#[utoipa::path(
    delete, path = "/accounts/{id}", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da conta")),
    responses(
        (status = 200, description = "Conta removida", body = AccountResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 422, description = "`account_has_balance`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<AccountResponse>, UseCaseError> {
    let response = usecases
        .remove_account
        .handle(&actor, RemoveAccountRequest { id })
        .await?;
    Ok(AccountResponse::of(&response.data))
}

#[utoipa::path(
    post, path = "/accounts/{id}/purge", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da conta")),
    responses(
        (status = 200, description = "Conta apagada", body = AccountResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Só o dono", body = ErrorBody),
        (status = 404, description = "Não encontrada", body = ErrorBody),
        (status = 422, description = "`account_has_transactions`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn purge(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<AccountResponse>, UseCaseError> {
    let response = usecases
        .purge_account
        .handle(&actor, PurgeAccountRequest { id })
        .await?;
    Ok(AccountResponse::of(&response.data))
}

#[utoipa::path(
    post, path = "/accounts/{id}/transfer", tag = "finance",
    params(("id" = Uuid, Path, description = "Id da conta de origem")),
    request_body = TransferBody,
    responses(
        (status = 200, description = "Os dois lados da transferência", body = TransferResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Conta não encontrada", body = ErrorBody),
        (status = 422, description = "Dados inválidos ou `transaction_before_opening`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn transfer(
    State(usecases): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<TransferBody>,
) -> Result<ApiJson<TransferResponse>, UseCaseError> {
    let response = usecases
        .transfer
        .handle(
            &actor,
            TransferBetweenAccountsRequest {
                from_account_id: id,
                to_account_id: body.to_account_id,
                amount: body.amount,
                occurred_on: body.occurred_on,
                description: body.description,
            },
        )
        .await?;
    Ok(ApiJson(TransferResponse {
        data: response.data.iter().map(TransactionData::from).collect(),
    }))
}
