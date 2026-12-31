use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, present};
use super::sharing::SharingState;
use super::transaction::TransactionData;
use crate::application::repositories::traits::account_repository::{AccountCloseView, AccountView};
use crate::application::usecases::account::BankInput;
use crate::application::usecases::account::get::{GetAccountRequest, GetAccountUseCase};
use crate::application::usecases::account::list::{ListAccountsRequest, ListAccountsUseCase};
use crate::application::usecases::account::list_removed::{
    ListRemovedAccountsRequest, ListRemovedAccountsUseCase,
};
use crate::application::usecases::account::purge::{PurgeAccountRequest, PurgeAccountUseCase};
use crate::application::usecases::account::register::{
    RegisterAccountRequest, RegisterAccountUseCase,
};
use crate::application::usecases::account::remove::{RemoveAccountRequest, RemoveAccountUseCase};
use crate::application::usecases::account::restore::{
    RestoreAccountRequest, RestoreAccountUseCase,
};
use crate::application::usecases::account::transfer::{
    TransferBetweenAccountsRequest, TransferBetweenAccountsUseCase,
};
use crate::application::usecases::account::update::{UpdateAccountRequest, UpdateAccountUseCase};
use crate::application::usecases::sharing::Sharing;
use crate::enterprise::entities::account::Account;

#[derive(Debug, Deserialize, ToSchema)]
pub struct BankBody {
    #[schema(example = "001")]
    bank_code: String,
    #[schema(example = "1234-5")]
    branch: String,
    #[schema(example = "98765-0")]
    number: String,
}

impl BankBody {
    fn input(self) -> BankInput {
        BankInput {
            bank_code: self.bank_code,
            branch: self.branch,
            number: self.number,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterAccountBody {
    #[schema(example = "Banco do Brasil")]
    name: String,
    #[schema(example = "bank")]
    kind: String,
    #[serde(default)]
    bank: Option<BankBody>,
    #[schema(example = 150_000)]
    opening_balance: i64,
    #[schema(example = "2026-01-01")]
    opening_on: NaiveDate,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateAccountBody {
    name: Option<String>,
    kind: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<BankBody>)]
    bank: Option<Option<BankBody>>,
    opening_balance: Option<i64>,
    opening_on: Option<NaiveDate>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TransferBody {
    to_account_id: Uuid,
    #[schema(example = 50_000)]
    amount: i64,
    #[schema(example = "2026-03-10")]
    occurred_on: NaiveDate,
    #[schema(example = "Depósito do caixa")]
    description: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BankData {
    bank_code: String,
    branch: String,
    number: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccountData {
    id: Uuid,
    name: String,
    #[schema(example = "bank")]
    kind: String,
    #[schema(required = true)]
    bank: Option<BankData>,
    opening_balance: i64,
    opening_on: NaiveDate,
    #[schema(example = 150_000)]
    balance: i64,
    has_transactions: bool,
    /// The account of a credit card with bills, which changes only through its card (ADR 0053)
    has_bills: bool,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
    /// `with_statement` or `without_statement` (ADR 0045 AccountReadAdditions)
    #[schema(example = "with_statement")]
    statement_mode: &'static str,
    /// The first month to close, `yyyy-MM`; null while not chosen
    #[schema(required = true, example = "2026-10")]
    first_close_month: Option<String>,
    /// The account's last live closed month, `yyyy-MM`; null without one ("Fechada até {mm/aaaa}")
    #[schema(required = true, example = "2026-11")]
    last_closed_month: Option<String>,
    /// The version `PATCH /accounts/{id}/close-settings` expects (0 while the account has the default)
    close_settings_version: i64,
}

impl AccountData {
    fn new(
        account: &Account,
        balance: i64,
        has_transactions: bool,
        has_bills: bool,
        close: &AccountCloseView,
    ) -> Self {
        let month = |month: NaiveDate| month.format("%Y-%m").to_string();
        Self {
            id: account.id(),
            name: account.name().to_string(),
            kind: account.kind().as_str().to_string(),
            bank: account.bank().map(|bank| BankData {
                bank_code: bank.bank_code().to_string(),
                branch: bank.branch().to_string(),
                number: bank.number().to_string(),
            }),
            opening_balance: account.opening_balance(),
            opening_on: account.opening_on(),
            balance,
            has_transactions,
            has_bills,
            created_at: account.created_at(),
            deleted_at: account.deleted_at(),
            statement_mode: close.statement_mode.as_str(),
            first_close_month: close.first_close_month.map(month),
            last_closed_month: close.last_closed_month.map(month),
            close_settings_version: close.version,
        }
    }
}

impl From<&AccountView> for AccountData {
    fn from(view: &AccountView) -> Self {
        Self::new(
            &view.account,
            view.balance,
            view.has_transactions,
            view.has_bills,
            &view.close,
        )
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccountBody {
    data: AccountData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccountDetailData {
    #[serde(flatten)]
    account: AccountData,
    /// The first live transaction's date; `null` when none. The latest allowed `opening_on`
    #[schema(required = true, example = "2026-10-10")]
    first_transaction_on: Option<NaiveDate>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccountDetailBody {
    data: AccountDetailData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccountTotalsData {
    /// Every account's balance added up, without the credit cards with bills
    #[schema(example = 35_000_000)]
    balance: i64,
    /// What each credit card with bills owes, added up; a card in credit doesn't lower it
    #[schema(example = 120_000)]
    cards_owed: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccountListMeta {
    page: u32,
    per_page: u32,
    total: i64,
    /// Of the whole company, not of the page
    totals: AccountTotalsData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccountListBody {
    data: Vec<AccountData>,
    meta: AccountListMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RemovedAccountData {
    #[serde(flatten)]
    account: AccountData,
    /// The version `POST /accounts/{id}/restore` expects
    #[schema(example = 1)]
    version: i64,
    /// Whether it was offered to another company when it was removed; the restore withdraws that
    #[schema(example = false)]
    shared: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RemovedAccountListBody {
    data: Vec<RemovedAccountData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RestoreAccountBody {
    #[schema(example = 1)]
    version: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TransferData {
    transfer_id: Uuid,
    outgoing: TransactionData,
    incoming: TransactionData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TransferResultBody {
    data: TransferData,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RemoveAccountQuery {
    /// Required `true`, from an owner, for an account with closed months
    #[serde(default)]
    pub(super) confirm_closed_months: bool,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RemovedAccountListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AccountListQuery {
    /// Only the accounts of this kind: `bank`, `cash` or `card`. The totals stay of the whole company
    #[param(example = "card")]
    kind: Option<String>,
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[utoipa::path(
    post,
    path = "/accounts",
    operation_id = "finance_account_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterAccountBody,
    responses(
        (status = 201, description = "The account, with its balance", body = AccountBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:create` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "Another account or card of the company has this name (`account_name_in_use`), or one was registered at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`): `bank` is required for `bank` and absent for `cash` and `card`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterAccountBody>,
) -> Result<(StatusCode, Json<AccountBody>), UseCaseError> {
    let response = RegisterAccountUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            RegisterAccountRequest {
                name: body.name,
                kind: body.kind,
                bank: body.bank.map(BankBody::input),
                opening_balance: body.opening_balance,
                opening_on: body.opening_on,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(AccountBody {
            data: AccountData::from(&response.data),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/accounts",
    operation_id = "finance_account_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(AccountListQuery),
    responses(
        (status = 200, description = "The company's accounts not removed, by name, each with its balance (the opening balance plus its transactions not removed)", body = AccountListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or kind (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<AccountListQuery>,
) -> Result<Json<AccountListBody>, UseCaseError> {
    let response = ListAccountsUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            ListAccountsRequest {
                kind: query.kind,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(AccountListBody {
        data: response.data.iter().map(AccountData::from).collect(),
        meta: AccountListMeta {
            page: response.meta.page,
            per_page: response.meta.per_page,
            total: response.meta.total,
            totals: AccountTotalsData {
                balance: response.totals.balance,
                cards_owed: response.totals.cards_owed,
            },
        },
    }))
}

#[utoipa::path(
    get,
    path = "/accounts/{id}",
    operation_id = "finance_account_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The account's id")),
    responses(
        (status = 200, description = "The account, with its balance and `first_transaction_on`", body = AccountDetailBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such account in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<AccountDetailBody>, UseCaseError> {
    let response = GetAccountUseCase::new(finance.repositories.clone())
        .handle(&actor, GetAccountRequest { id })
        .await?;
    Ok(Json(AccountDetailBody {
        data: AccountDetailData {
            account: AccountData::from(&response.data),
            first_transaction_on: response.first_transaction_on,
        },
    }))
}

#[utoipa::path(
    patch,
    path = "/accounts/{id}",
    operation_id = "finance_account_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The account's id")),
    request_body(
        content = UpdateAccountBody,
        description = "Only the fields that change; `bank: null` clears the bank details (a `cash` or `card` account). Once the account has transactions (`has_transactions`), the kind never changes, and the opening balance (any value) and the opening date (not after `first_transaction_on`) change by the owner only; before that, with `account:update` as any field"
    ),
    responses(
        (status = 200, description = "The account with the changes and `first_transaction_on`", body = AccountDetailBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:update`, or the opening balance or date of an account with transactions changed by someone other than the owner (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such account in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another account or card has this name (`account_name_in_use`), or it was changed at the same time, or a transaction was written before the new opening date meanwhile (`conflict`)", body = ErrorBody),
        (status = 422, description = "The kind changes after the first transaction, or the opening date goes after the first live transaction (`account_has_transactions`), or the kind changes while a card not removed debits the account (`account_has_card`), or it is a credit card's own account (`card_has_bills`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateAccountBody>,
) -> Result<Json<AccountDetailBody>, UseCaseError> {
    let response = UpdateAccountUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            UpdateAccountRequest {
                id,
                name: body.name,
                kind: body.kind,
                bank: body.bank.map(|bank| bank.map(BankBody::input)),
                opening_balance: body.opening_balance,
                opening_on: body.opening_on,
            },
        )
        .await?;
    Ok(Json(AccountDetailBody {
        data: AccountDetailData {
            account: AccountData::from(&response.data),
            first_transaction_on: response.first_transaction_on,
        },
    }))
}

#[utoipa::path(
    delete,
    path = "/accounts/{id}",
    operation_id = "finance_account_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The account's id"),
        RemoveAccountQuery,
    ),
    responses(
        (status = 200, description = "The account, removed", body = AccountBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such account in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The account was changed, or got a transaction, at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The balance is not zero (`account_has_balance`), or a card not removed debits the account (`account_has_card`), or it is a credit card's own account (`card_has_bills`), or it has closed months and the caller is not an owner confirming with `confirm_closed_months` (`account_has_closed_months`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<RemoveAccountQuery>,
) -> Result<Json<AccountBody>, UseCaseError> {
    let response = RemoveAccountUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            RemoveAccountRequest {
                id,
                confirm_closed_months: query.confirm_closed_months,
            },
        )
        .await?;
    Ok(Json(AccountBody {
        data: AccountData::from(&response.data),
    }))
}

#[utoipa::path(
    get,
    path = "/accounts/removed",
    operation_id = "finance_account_removed_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(RemovedAccountListQuery),
    responses(
        (status = 200, description = "The company's removed accounts, the latest removed first, each with its balance and the version its restore expects", body = RemovedAccountListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:delete` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list_removed(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<RemovedAccountListQuery>,
) -> Result<Json<RemovedAccountListBody>, UseCaseError> {
    let response = ListRemovedAccountsUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            ListRemovedAccountsRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(RemovedAccountListBody {
        data: response
            .data
            .iter()
            .map(|row| RemovedAccountData {
                account: AccountData::from(&row.view),
                version: row.view.account.version(),
                shared: row.shared,
            })
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    post,
    path = "/accounts/{id}/restore",
    operation_id = "finance_account_restore",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The removed account's id")),
    request_body = RestoreAccountBody,
    responses(
        (status = 200, description = "The account, back in the list with the transactions it had", body = AccountBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `account:delete`, or an integration key when the account is shared with another company (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such account in the company, or it isn't removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another account or card of the company has this name (`account_name_in_use`), or the account changed since `version` (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn restore(
    State(sharing): SharingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RestoreAccountBody>,
) -> Result<Json<AccountBody>, UseCaseError> {
    let response = RestoreAccountUseCase::new(Sharing::clone(&sharing))
        .handle(
            &actor,
            RestoreAccountRequest {
                id,
                version: body.version,
            },
        )
        .await?;
    Ok(Json(AccountBody {
        data: AccountData::from(&response.data),
    }))
}

#[utoipa::path(
    post,
    path = "/accounts/{id}/purge",
    operation_id = "finance_account_purge",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The account's id, removed or not")),
    responses(
        (status = 200, description = "The account as it was before it was erased", body = AccountBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the owner purges (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such account in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "A transaction was registered at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The account has transactions, even removed ones (`account_has_transactions`), or a card, even removed, debits it (`account_has_card`), or it is a credit card's own account (`card_has_bills`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<AccountBody>, UseCaseError> {
    let response = PurgeAccountUseCase::new(finance.repositories.clone())
        .handle(&actor, PurgeAccountRequest { id })
        .await?;
    Ok(Json(AccountBody {
        data: AccountData::new(
            &response.data,
            response.data.opening_balance(),
            false,
            false,
            &AccountCloseView::default_for(response.data.kind()),
        ),
    }))
}

#[utoipa::path(
    post,
    path = "/accounts/{id}/transfer",
    operation_id = "finance_account_transfer",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The account the money leaves"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per transfer, sent again with every retry of the same request. For 7 days, the same key and body answer the transfer the first request saved, and save nothing"),
    ),
    request_body = TransferBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key`, account and body again: the transfer the first request saved, as it is now with `transaction:read`, and as it was registered without it; nothing is saved", body = TransferResultBody),
        (status = 201, description = "The two transactions of the transfer, with the same `transfer_id` as their `origin_id`", body = TransferResultBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `transaction:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "One of the accounts doesn't exist in the company, or was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "An account was removed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The same account on both sides, a date before an account's opening, or invalid data (`invalid`, with `field`); the `Idempotency-Key` already saved a record with another account or body (`idempotency_key_reused`), or the transfer was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn transfer(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<TransferBody>,
) -> Result<(StatusCode, Json<TransferResultBody>), UseCaseError> {
    let response = TransferBetweenAccountsUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            TransferBetweenAccountsRequest {
                retry,
                from_account_id: id,
                to_account_id: body.to_account_id,
                amount: body.amount,
                occurred_on: body.occurred_on,
                description: body.description,
            },
        )
        .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    let transfer = response.data;
    Ok((
        status,
        Json(TransferResultBody {
            data: TransferData {
                transfer_id: transfer.transfer_id,
                outgoing: TransactionData::transfer_side(
                    &transfer.outgoing,
                    transfer.from_account_name.as_deref(),
                    transfer.incoming.account_id(),
                    transfer.to_account_name.as_deref(),
                ),
                incoming: TransactionData::transfer_side(
                    &transfer.incoming,
                    transfer.to_account_name.as_deref(),
                    transfer.outgoing.account_id(),
                    transfer.from_account_name.as_deref(),
                ),
            },
        }),
    ))
}
