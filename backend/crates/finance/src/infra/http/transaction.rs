use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, PaymentCardData, present};
use crate::application::repositories::traits::transaction_repository::{
    EntryAdvance, TransactionEntry,
};
use crate::application::usecases::Labels;
use crate::application::usecases::transaction::get::{
    GetTransactionRequest, GetTransactionUseCase,
};
use crate::application::usecases::transaction::list::{
    ListTransactionsRequest, ListTransactionsUseCase,
};
use crate::application::usecases::transaction::register::{
    RegisterTransactionRequest, RegisterTransactionUseCase,
};
use crate::application::usecases::transaction::remove::{
    RemoveTransactionRequest, RemoveTransactionUseCase,
};
use crate::application::usecases::transaction::update::{
    UpdateTransactionRequest, UpdateTransactionUseCase,
};
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterTransactionBody {
    account_id: Uuid,
    /// Paid with this card; `account_id`: the bank account a debit card debits now, or the credit card's own
    card_id: Option<Uuid>,
    /// Credit card only: in how many bills it falls, one when absent
    #[schema(minimum = 1, maximum = 99, example = 3)]
    installments: Option<i16>,
    #[schema(example = "out")]
    direction: String,
    #[schema(example = 32_000)]
    amount: i64,
    #[schema(example = "2026-03-10")]
    occurred_on: NaiveDate,
    #[schema(example = "Conta de luz de março")]
    description: String,
    category_id: Uuid,
    planting_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateTransactionBody {
    /// The transaction's version as read (a transfer: either side's; both are equal)
    #[schema(example = 0)]
    version: i64,
    /// Never changes (422 `transaction_edit_ended` when different)
    #[schema(example = "out")]
    direction: Option<String>,
    /// Never changes, as `direction`
    #[schema(example = 58_000)]
    amount: Option<i64>,
    /// Never changes, as `direction`
    #[schema(example = "2026-10-12")]
    occurred_on: Option<NaiveDate>,
    #[schema(example = "Conserto do secador")]
    description: Option<String>,
    /// Manual only; never changes, as `direction`
    account_id: Option<Uuid>,
    /// Manual only; same kind as the direction
    category_id: Option<Uuid>,
    /// Manual Out only; `null` clears
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    planting_id: Option<Option<Uuid>>,
    /// Transfer only: the Out side's account; never changes
    from_account_id: Option<Uuid>,
    /// Transfer only: the In side's account; never changes
    to_account_id: Option<Uuid>,
}

/// ADR 0025 AC-11: the `Out` of a payment another company made with this company's account, which
/// the screen labels "Pagamento da {company_name}: {description}", or the `In` of a refund of it on
/// the credit card, whose `description` already says it (ADR 0053 D10)
#[derive(Debug, Serialize, ToSchema)]
pub struct TransactionIntercompanyData {
    pub(super) payment_id: Uuid,
    /// The paying company's name as it was at the payment
    #[schema(example = "Cerealista Pioneiro")]
    pub(super) company_name: String,
    /// The live refund this is (`DELETE /intercompany-refunds/{id}`), `null` for the payment and for a refund already undone
    #[schema(required = true)]
    pub(super) refund_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TransactionData {
    id: Uuid,
    account_id: Uuid,
    /// The account's name, also when the account was removed; `null` only when no account with this id exists in the company
    #[schema(required = true, example = "Caixa")]
    account_name: Option<String>,
    /// The card it was paid with (ADR 0053 D3), also when the card was removed; `null` without one
    #[schema(required = true)]
    card: Option<PaymentCardData>,
    #[schema(example = "out")]
    direction: String,
    amount: i64,
    occurred_on: NaiveDate,
    description: String,
    /// `manual`, `settlement`, `transfer`, `intercompany` (another company's payment from this account, ADR 0025, or with `direction` `in` its refund, ADR 0053), `card_bill` (the payment of a credit card's bill, ADR 0053), `card_refund` (a refund on a credit card) or `credit_return` (a customer's credit given back)
    #[schema(example = "manual")]
    origin: String,
    #[schema(required = true)]
    origin_id: Option<Uuid>,
    #[schema(required = true)]
    category_id: Option<Uuid>,
    #[schema(required = true, example = "Energia")]
    category_name: Option<String>,
    #[schema(required = true)]
    title_id: Option<Uuid>,
    /// Origin `intercompany` only (ADR 0025)
    #[schema(required = true)]
    intercompany: Option<TransactionIntercompanyData>,
    #[schema(required = true)]
    counterpart_account_id: Option<Uuid>,
    /// The other side's account name on a side of a transfer or of a bill's payment, also when that account was removed
    #[schema(required = true)]
    counterpart_account_name: Option<String>,
    #[schema(required = true, example = 68_000)]
    balance_after: Option<i64>,
    #[schema(required = true)]
    planting_id: Option<Uuid>,
    #[schema(required = true, example = "Talhão A · Soja 2025/26")]
    planting_name: Option<String>,
    /// Concurrency token for `PATCH /transactions/{id}`
    #[schema(example = 0)]
    version: i64,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
    /// Only `true`: money of a reversed payment, kept as the customer's credit
    #[serde(skip_serializing_if = "Option::is_none")]
    customer_credit: Option<bool>,
    /// The contract it is the live advance of; absent without `contract:read` and `title:read`
    #[serde(skip_serializing_if = "Option::is_none")]
    contract_advance: Option<EntryAdvanceData>,
    /// Only `true`: a payroll line, for who may not see it; the description is "Pagamento de pessoal" and what it pays is `null`
    #[serde(skip_serializing_if = "Option::is_none")]
    payroll_hidden: Option<bool>,
    /// Only in the list: why a reversed one was reversed; absent without `change_record:read`, and when nobody said
    #[serde(skip_serializing_if = "Option::is_none")]
    reversal_reason: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EntryAdvanceData {
    contract_id: Uuid,
    /// The entry already existed: undoing the advance leaves it in the account
    linked: bool,
}

impl From<EntryAdvance> for EntryAdvanceData {
    fn from(advance: EntryAdvance) -> Self {
        Self {
            contract_id: advance.contract_id,
            linked: advance.linked,
        }
    }
}

impl TransactionData {
    fn base(transaction: &Transaction) -> Self {
        Self {
            id: transaction.id(),
            account_id: transaction.account_id(),
            account_name: None,
            card: None,
            direction: transaction.direction().as_str().to_string(),
            amount: transaction.amount(),
            occurred_on: transaction.occurred_on(),
            description: transaction.description().to_string(),
            origin: transaction.origin().as_str().to_string(),
            origin_id: transaction.origin().origin_id(),
            category_id: transaction.origin().category_id(),
            category_name: None,
            title_id: None,
            intercompany: None,
            counterpart_account_id: None,
            counterpart_account_name: None,
            balance_after: None,
            planting_id: transaction.planting_id(),
            planting_name: None,
            version: transaction.version(),
            created_at: transaction.created_at(),
            deleted_at: transaction.deleted_at(),
            customer_credit: None,
            contract_advance: None,
            payroll_hidden: None,
            reversal_reason: None,
        }
    }

    pub fn new(entry: &TransactionEntry, labels: &Labels) -> Self {
        let data = Self {
            account_name: labels
                .account(entry.transaction.account_id())
                .map(str::to_string),
            card: labels
                .transaction_card(entry.transaction.id())
                .map(PaymentCardData::from),
            category_id: entry.category_id,
            category_name: entry
                .category_id
                .and_then(|id| labels.category(id))
                .map(|category| category.name().to_string()),
            title_id: entry.title_id,
            intercompany: match entry.transaction.origin() {
                TransactionOrigin::Intercompany(id) => {
                    labels
                        .intercompany(id)
                        .map(|view| TransactionIntercompanyData {
                            payment_id: view.id,
                            company_name: view.other_company_name.clone(),
                            refund_id: labels.intercompany_refund(entry.transaction.id()),
                        })
                }
                _ => None,
            },
            counterpart_account_id: entry.counterpart_account_id,
            counterpart_account_name: entry
                .counterpart_account_id
                .and_then(|id| labels.account(id))
                .map(str::to_string),
            balance_after: Some(entry.balance_after),
            customer_credit: entry.customer_credit.then_some(true),
            contract_advance: entry.advance.map(EntryAdvanceData::from),
            planting_name: entry
                .transaction
                .planting_id()
                .and_then(|id| labels.planting(id)),
            ..Self::base(&entry.transaction)
        };
        if entry.payroll_hidden {
            data.hidden()
        } else {
            data
        }
    }

    /// Only what the balance needs: the date, the amount and the account.
    fn hidden(self) -> Self {
        Self {
            card: None,
            origin_id: None,
            category_id: None,
            category_name: None,
            title_id: None,
            intercompany: None,
            planting_id: None,
            planting_name: None,
            customer_credit: None,
            contract_advance: None,
            payroll_hidden: Some(true),
            ..self
        }
    }

    pub fn transfer_side(
        transaction: &Transaction,
        account_name: Option<&str>,
        counterpart_account_id: Uuid,
        counterpart_account_name: Option<&str>,
    ) -> Self {
        Self {
            account_name: account_name.map(str::to_string),
            counterpart_account_id: Some(counterpart_account_id),
            counterpart_account_name: counterpart_account_name.map(str::to_string),
            ..Self::base(transaction)
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TransactionBody {
    data: TransactionData,
}

/// An account's balance at the start and at the end of the listed period, in cents
#[derive(Debug, Serialize, ToSchema)]
pub struct TransactionPeriodBalanceData {
    account_id: Uuid,
    #[schema(example = "Caixa")]
    account_name: String,
    /// Before every lançamento dated `from` (without `from`, the account's opening balance)
    #[schema(example = 150_000)]
    opening: i64,
    /// After every lançamento dated up to `to` (without `to`, all of them)
    #[schema(example = 137_000)]
    closing: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TransactionListBody {
    data: Vec<TransactionData>,
    meta: PageMeta,
    /// Only for the assistant (#111 AC-8c, F-5), which never gets `balance_after`: one per account
    /// not removed (only `account_id`'s when given), by name; `direction`, `category_id` and
    /// `planting_id` don't change them; absent unless `from` is a month's first day and `to` a
    /// month's last day before today, São Paulo date (whole calendar months, L-1)
    #[serde(skip_serializing_if = "Option::is_none")]
    period_balances: Option<Vec<TransactionPeriodBalanceData>>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TransactionListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    account_id: Option<Uuid>,
    #[param(example = "2026-03-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    to: Option<NaiveDate>,
    #[param(example = "out")]
    direction: Option<String>,
    category_id: Option<Uuid>,
    planting_id: Option<Uuid>,
    /// `true`: also the reversed ones (`deleted_at`), which count as zero
    include_reversed: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveTransactionBody {
    /// Why, 10 characters or more. Kept with the transaction and in the history
    #[schema(required = true, value_type = String, example = "Lançada em duplicidade.")]
    reason: Option<String>,
}

#[utoipa::path(
    post,
    path = "/transactions",
    operation_id = "finance_transaction_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per transaction, sent again with every retry of the same request. For 7 days, the same key and body answer the transaction the first request saved, and save nothing")),
    request_body = RegisterTransactionBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the transaction the first request saved, as it is now with `transaction:read`; without it, as it was registered and with `balance_after` `null`; nothing is saved", body = TransactionBody),
        (status = 201, description = "The manual transaction, with the account's balance after it", body = TransactionBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `transaction:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The card, or: The account, the category, or the plantio (`planting_id`) doesn't exist in the company, or was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "`card_id` debits another account than `account_id`, or has another account of its own (`card_account_changed`); The account or the category was removed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The date before a credit card started (`card_before_start`), its account sent without `card_id` (`card_has_bills`), or the month of a bill already checked (`period_closed`); `card_id` on an `in` (`invalid`, with `field`); An income category on an `out`, or an expense one on an `in` (`category_kind_mismatch`), a date before the account's opening, or invalid data (`invalid`, with `field`), such as a plantio on an `in` (`planting_id`); the `Idempotency-Key` already saved a record with another body (`idempotency_key_reused`), or the transaction was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterTransactionBody>,
) -> Result<(StatusCode, Json<TransactionBody>), UseCaseError> {
    let response =
        RegisterTransactionUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                RegisterTransactionRequest {
                    retry,
                    account_id: body.account_id,
                    card_id: body.card_id,
                    installments: body.installments,
                    direction: body.direction,
                    amount: body.amount,
                    occurred_on: body.occurred_on,
                    description: body.description,
                    category_id: body.category_id,
                    planting_id: body.planting_id,
                },
            )
            .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((
        status,
        Json(TransactionBody {
            data: TransactionData {
                balance_after: (!response.hides_balance).then_some(response.data.balance_after),
                ..TransactionData::new(&response.data, &response.labels)
            },
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/transactions",
    operation_id = "finance_transaction_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(TransactionListQuery),
    responses(
        (status = 200, description = "The company's transactions not removed, latest first (`occurred_on`, `created_at`, then `id`), each with its account's balance after it. A settlement's transaction has its title's category, so `category_id` finds it too; `from` and `to` are dates, both included", body = TransactionListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `transaction:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, direction, or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<TransactionListQuery>,
) -> Result<Json<TransactionListBody>, UseCaseError> {
    let response =
        ListTransactionsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .including_reversed(query.include_reversed.unwrap_or(false))
            .handle(
                &actor,
                ListTransactionsRequest {
                    page: query.page,
                    per_page: query.per_page,
                    account_id: query.account_id,
                    from: query.from,
                    to: query.to,
                    direction: query.direction,
                    category_id: query.category_id,
                    planting_id: query.planting_id,
                },
            )
            .await?;
    Ok(Json(TransactionListBody {
        data: response
            .data
            .iter()
            .map(|entry| TransactionData {
                reversal_reason: entry
                    .transaction
                    .reversal_reason()
                    .filter(|_| response.reads_reasons && !entry.payroll_hidden)
                    .map(str::to_string),
                ..TransactionData::new(entry, &response.labels)
            })
            .collect(),
        meta: response.meta,
        period_balances: response.period_balances.map(|balances| {
            balances
                .into_iter()
                .map(|balance| TransactionPeriodBalanceData {
                    account_id: balance.account_id,
                    account_name: balance.account_name,
                    opening: balance.opening,
                    closing: balance.closing,
                })
                .collect()
        }),
    }))
}

#[utoipa::path(
    get,
    path = "/transactions/{id}",
    operation_id = "finance_transaction_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The transaction's id")),
    responses(
        (status = 200, description = "The transaction, with the account's balance after it", body = TransactionBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `transaction:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such transaction in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TransactionBody>, UseCaseError> {
    let response = GetTransactionUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetTransactionRequest { id })
        .await?;
    Ok(Json(TransactionBody {
        data: TransactionData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    delete,
    path = "/transactions/{id}",
    operation_id = "finance_transaction_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The transaction's id")),
    request_body = RemoveTransactionBody,
    responses(
        (status = 200, description = "The transaction, reversed (a transfer's, both sides): it counts no more; `balance_after` and the names are null", body = TransactionBody),
        (status = 400, description = "Malformed id or body (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `transaction:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such transaction in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was removed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `reason`: absent, or fewer than 10 characters; a settlement's transaction, removed only with its settlement (`transaction_from_settlement`); another company's payment from this account, reversed only with the payment (`transaction_from_intercompany_payment`); a customer's credit given back, undone in the credit (`transaction_of_customer_credit`); `invalid` on `account_id` (the account was removed: restore it before undoing)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<RemoveTransactionBody>>,
) -> Result<Json<TransactionBody>, UseCaseError> {
    let response = RemoveTransactionUseCase::new(finance.repositories.clone())
        .explaining(body.and_then(|ApiJson(body)| body.reason))
        .handle(&actor, RemoveTransactionRequest { id })
        .await?;
    Ok(Json(TransactionBody {
        data: TransactionData::base(&response.data),
    }))
}

#[utoipa::path(
    patch,
    path = "/transactions/{id}",
    operation_id = "finance_transaction_update",
    tag = "finance",
    description = "Corrects the description, the category or the plantio of a manual transaction, or the description of a transfer (both sides, one commit). The account, the amount, the date and the direction are never corrected (`transaction_edit_ended`): remove the transaction and register another; they are accepted only when equal to what is saved. Partial body: only the fields that change, plus `version`. `from_account_id` is the Out side's account and `to_account_id` the In side's, whichever side `{id}` is. A body that changes nothing writes nothing. Owner or `transaction:update`.",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "A manual transaction, or either side of a transfer")),
    request_body = UpdateTransactionBody,
    responses(
        (status = 200, description = "The side addressed, as `GET` answers it (`balance_after`, names, counterpart, new `version`)", body = TransactionBody),
        (status = 400, description = "Malformed id or body, an unknown field such as `title_id` or `origin` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `transaction:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such transaction in the company, or it was removed; or the new category doesn't exist in the company or was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "`version` is not the saved one (a transfer: either side's), or a concurrent write won (`conflict`). Nothing written", body = ErrorBody),
        (status = 422, description = "A settlement's transaction (`transaction_from_settlement`); another company's payment from this account (`transaction_from_intercompany_payment`); a customer's credit given back (`transaction_of_customer_credit`); another account, amount, date or direction (`transaction_edit_ended`); `invalid` on a field of the other shape, on `description` or `planting_id` (a plantio on the entry of a contract's advance or of its return too); `category_kind_mismatch`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateTransactionBody>,
) -> Result<Json<TransactionBody>, UseCaseError> {
    let response =
        UpdateTransactionUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                UpdateTransactionRequest {
                    id,
                    version: body.version,
                    direction: body.direction,
                    amount: body.amount,
                    occurred_on: body.occurred_on,
                    description: body.description,
                    account_id: body.account_id,
                    category_id: body.category_id,
                    planting_id: body.planting_id,
                    from_account_id: body.from_account_id,
                    to_account_id: body.to_account_id,
                },
            )
            .await?;
    Ok(Json(TransactionBody {
        data: TransactionData::new(&response.data, &response.labels),
    }))
}
