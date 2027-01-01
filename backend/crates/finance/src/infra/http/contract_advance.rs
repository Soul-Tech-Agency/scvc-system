use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::repositories::traits::contract_repository::{
    AdvanceMoveLine, ContractAdvanceLine,
};
use crate::application::usecases::Labels;
use crate::application::usecases::contract::figures::ContractView;
use crate::application::usecases::contract_advance::deduct::{
    DeductAdvanceRequest, DeductAdvanceUseCase,
};
use crate::application::usecases::contract_advance::give_back::{
    GiveBackAdvanceRequest, GiveBackAdvanceUseCase,
};
use crate::application::usecases::contract_advance::link::{
    LinkAdvanceRequest, LinkAdvanceUseCase, ListLinkableEntriesRequest, ListLinkableEntriesUseCase,
};
use crate::application::usecases::contract_advance::register::{
    RegisterAdvanceRequest, RegisterAdvanceUseCase,
};
use crate::application::usecases::contract_advance::reverse::{
    ReverseAdvanceRequest, ReverseAdvanceUseCase,
};
use crate::application::usecases::contract_advance::undo_return::{
    UndoReturnRequest, UndoReturnUseCase,
};
use crate::application::usecases::contract_advance::{BillAdvance, balance};
use crate::enterprise::entities::contract_advance::{AdvanceMoveTarget, AdvanceReversal};
use crate::enterprise::entities::transaction::Transaction;

/// The money advanced on the contract, in cents; reversed ones count in no figure
#[derive(Debug, Serialize, ToSchema)]
pub struct ContractAdvancesData {
    advanced: i64,
    deducted: i64,
    returned: i64,
    balance: i64,
    /// Oldest money first, reversed ones included
    items: Vec<ContractAdvanceData>,
    /// The bills of the contract's loads and fixations the balance can be deducted from, the first
    /// due first, at most 50; empty without a balance, absent while deducting is off
    #[serde(skip_serializing_if = "Option::is_none")]
    open_titles: Option<Vec<AdvanceOpenTitleData>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdvanceOpenTitleData {
    title_id: Uuid,
    /// The day of the load, or of the fixation
    load_on: NaiveDate,
    /// The bill is a fixation's, shared by its loads
    #[schema(required = false)]
    fixation: bool,
    /// The first open installment's
    due_on: NaiveDate,
    open_amount: i64,
}

/// What can be deducted from the bill
#[derive(Debug, Serialize, ToSchema)]
pub struct TitleContractAdvanceData {
    contract_id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    contract_number: Option<String>,
    /// What the contract has in advance
    balance: i64,
    /// The balance, up to what the bill still owes
    available: i64,
    /// The taxes withheld on the purchase, already out of the bill; 0 on a sale
    tax_withheld: i64,
    /// The advances with something left, the oldest money first
    items: Vec<TitleContractAdvanceItemData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TitleContractAdvanceItemData {
    paid_on: NaiveDate,
    balance: i64,
}

impl From<&BillAdvance> for TitleContractAdvanceData {
    fn from(advance: &BillAdvance) -> Self {
        Self {
            contract_id: advance.contract.id(),
            contract_number: advance
                .contract
                .number()
                .map(|number| number.as_str().to_string()),
            balance: balance(&advance.lines),
            available: advance.available,
            tax_withheld: advance.tax_withheld,
            items: advance
                .lines
                .iter()
                .map(|line| TitleContractAdvanceItemData {
                    paid_on: line.paid_on,
                    balance: line.balance(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractAdvanceData {
    id: Uuid,
    paid_on: NaiveDate,
    amount: i64,
    balance: i64,
    /// Only with `account:read`
    #[serde(skip_serializing_if = "Option::is_none")]
    account_name: Option<String>,
    /// The entry already existed: undoing leaves it in the account
    linked: bool,
    /// Absent for an integration key and the assistant
    #[serde(skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    created_by_name: Option<String>,
    created_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reversal: Option<AdvanceReversalData>,
    moves: Vec<ContractAdvanceMoveData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractAdvanceMoveData {
    id: Uuid,
    /// `deduction` or `return`
    #[schema(example = "deduction")]
    kind: String,
    moved_on: NaiveDate,
    amount: i64,
    /// The bill of a deduction
    #[serde(skip_serializing_if = "Option::is_none")]
    title_id: Option<Uuid>,
    /// The day of the load that bill is of, or of the fixation
    #[serde(skip_serializing_if = "Option::is_none")]
    load_on: Option<NaiveDate>,
    /// The bill is a fixation's, shared by its loads
    #[schema(required = false)]
    fixation: bool,
    /// Of a deduction, what `POST /offsets/{id}/reverse` undoes
    #[serde(skip_serializing_if = "Option::is_none")]
    offset_id: Option<Uuid>,
    /// Of a return, only with `account:read`
    #[serde(skip_serializing_if = "Option::is_none")]
    account_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reversal: Option<AdvanceReversalData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdvanceReversalData {
    at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    by_name: Option<String>,
    /// Empty for an integration key and the assistant
    reason: String,
}

impl AdvanceReversalData {
    fn of(reversal: Option<&AdvanceReversal>, labels: &Labels) -> Option<Self> {
        reversal.map(|reversal| Self {
            at: reversal.at,
            by_name: labels.member(reversal.by).map(str::to_string),
            reason: reversal.reason.clone(),
        })
    }
}

impl ContractAdvanceMoveData {
    fn of(line: &AdvanceMoveLine, labels: &Labels) -> Self {
        let entry = &line.entry;
        Self {
            id: entry.id,
            kind: if entry.is_return() {
                "return".to_string()
            } else {
                "deduction".to_string()
            },
            moved_on: entry.moved_on,
            amount: entry.amount,
            title_id: line.title_id,
            load_on: line.load_on,
            fixation: line.fixation,
            offset_id: match entry.target {
                AdvanceMoveTarget::Deduction { offset_id } => Some(offset_id),
                AdvanceMoveTarget::Return { .. } => None,
            },
            account_name: line
                .account_id
                .and_then(|id| labels.account(id))
                .map(str::to_string),
            reversal: AdvanceReversalData::of(entry.reversed.as_ref(), labels),
        }
    }
}

impl ContractAdvanceData {
    fn of(line: &ContractAdvanceLine, labels: &Labels) -> Self {
        let advance = &line.advance;
        Self {
            id: advance.id,
            paid_on: line.paid_on,
            amount: advance.amount,
            balance: line.balance(),
            account_name: labels.account(line.account_id).map(str::to_string),
            linked: advance.linked,
            notes: advance.notes.clone(),
            created_by_name: labels.member(advance.created_by).map(str::to_string),
            created_at: advance.created_at,
            reversal: AdvanceReversalData::of(advance.reversed.as_ref(), labels),
            moves: line
                .moves
                .iter()
                .map(|used| ContractAdvanceMoveData::of(used, labels))
                .collect(),
        }
    }
}

impl ContractAdvancesData {
    pub(super) fn of(view: &ContractView, labels: &Labels) -> Option<Self> {
        let lines = view.advances.as_deref()?;
        let live = || lines.iter().filter(|line| line.advance.is_live());
        Some(Self {
            advanced: live().map(|line| line.advance.amount).sum(),
            deducted: live().map(|line| line.moved().0).sum(),
            returned: live().map(|line| line.moved().1).sum(),
            balance: live().map(ContractAdvanceLine::balance).sum(),
            items: lines
                .iter()
                .map(|line| ContractAdvanceData::of(line, labels))
                .collect(),
            open_titles: view.open_bills.as_ref().map(|bills| {
                bills
                    .iter()
                    .map(|bill| AdvanceOpenTitleData {
                        title_id: bill.title_id,
                        load_on: bill.load_on,
                        fixation: bill.fixation,
                        due_on: bill.due_on,
                        open_amount: bill.open_amount,
                    })
                    .collect()
            }),
        })
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterContractAdvanceBody {
    /// One of the company's bank or cash accounts
    account_id: Uuid,
    /// Cents, above 0
    #[schema(example = 2_000_000, minimum = 1)]
    amount: i64,
    /// Today (Brasília) or earlier, not before the account's opening
    #[schema(example = "2027-02-05")]
    paid_on: NaiveDate,
    #[schema(max_length = 10000)]
    notes: Option<String>,
    /// It passes what the contract is still worth and the person saw it
    #[serde(default)]
    confirm_above_contract: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkContractAdvanceBody {
    /// One of the entries `linkable-transactions` answers
    transaction_id: Uuid,
    /// It passes what the contract is still worth and the person saw it
    #[serde(default)]
    confirm_above_contract: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DeductContractAdvanceBody {
    /// Cents, above 0, at most the contract's balance in advance and what the bill still owes
    #[schema(example = 2_000_000, minimum = 1)]
    amount: i64,
    /// The bill's version the screen read
    #[schema(example = 3)]
    version: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct GiveBackContractAdvanceBody {
    /// Cents, above 0, at most what is left of the oldest advance with a balance
    #[schema(example = 300_000, minimum = 1)]
    amount: i64,
    /// The day the money moved: not after today, nor before the account's opening or the advance it
    /// gives back
    returned_on: NaiveDate,
    /// An own bank or cash account
    account_id: Uuid,
}

/// The bill and the contract after the deduction
#[derive(Debug, Serialize, ToSchema)]
pub struct AdvanceDeductedData {
    title_id: Uuid,
    /// What the bill still owes
    #[schema(example = 2_800_000)]
    title_open_amount: i64,
    /// What the contract still has in advance
    #[schema(example = 0)]
    balance: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdvanceDeductedBody {
    data: AdvanceDeductedData,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LinkableTransactionsQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    /// Part of the description, or the exact value as typed on the screen
    #[param(example = "20.000,00")]
    search: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LinkableTransactionData {
    id: Uuid,
    occurred_on: NaiveDate,
    description: String,
    amount: i64,
    /// Only with `account:read`
    #[serde(skip_serializing_if = "Option::is_none")]
    account_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    category_name: Option<String>,
}

impl LinkableTransactionData {
    fn of(entry: &Transaction, labels: &Labels) -> Self {
        Self {
            id: entry.id(),
            occurred_on: entry.occurred_on(),
            description: entry.description().to_string(),
            amount: entry.amount(),
            account_name: labels.account(entry.account_id()).map(str::to_string),
            category_name: entry
                .origin()
                .category_id()
                .and_then(|id| labels.category(id))
                .map(|category| category.name().to_string()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LinkableTransactionListBody {
    data: Vec<LinkableTransactionData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReverseContractAdvanceBody {
    /// Trimmed; 10 to 200 characters
    #[schema(
        example = "Lançado no contrato errado",
        min_length = 10,
        max_length = 200
    )]
    reason: String,
}

/// The advance alone; the contract answers its figures
#[derive(Debug, Serialize, ToSchema)]
pub struct SavedContractAdvanceData {
    id: Uuid,
    contract_id: Uuid,
    amount: i64,
    paid_on: NaiveDate,
    balance: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SavedContractAdvanceBody {
    data: SavedContractAdvanceData,
}

impl From<ContractAdvanceLine> for SavedContractAdvanceBody {
    fn from(line: ContractAdvanceLine) -> Self {
        Self {
            data: SavedContractAdvanceData {
                id: line.advance.id,
                contract_id: line.advance.contract_id,
                amount: line.advance.amount,
                paid_on: line.paid_on,
                balance: line.balance(),
            },
        }
    }
}

#[utoipa::path(
    post,
    path = "/contracts/{id}/advances",
    operation_id = "finance_contract_advance_register",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The contract's id"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per advance, sent again with every retry of the same request. For 7 days, the same key and body answer the advance the first request saved, and save nothing"),
    ),
    request_body = RegisterContractAdvanceBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the advance the first request saved; nothing is saved", body = SavedContractAdvanceBody),
        (status = 201, description = "The advance: one transaction of the account, out on a purchase contract and in on a sale one; no title", body = SavedContractAdvanceBody),
        (status = 400, description = "Malformed id, body or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create`, `contract:read` or `title:read`, or not a person on screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract or account in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The contract changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`contract_advance_unavailable`; `invalid` on `amount`, `paid_on`, `account_id` (a card) or `notes`; `contract_closed`; `advance_above_contract`: above what the contract is still worth, sent again with `confirm_above_contract`; the account of a credit card (`card_has_bills`); in a closed month (`period_closed`); `idempotency_key_reused`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<RegisterContractAdvanceBody>,
) -> Result<(StatusCode, Json<SavedContractAdvanceBody>), UseCaseError> {
    let response = RegisterAdvanceUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            RegisterAdvanceRequest {
                contract_id: id,
                account_id: body.account_id,
                amount: body.amount,
                paid_on: body.paid_on,
                notes: body.notes,
                above_contract_confirmed: body.confirm_above_contract,
                retry,
            },
        )
        .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((status, Json(response.data.into())))
}

#[utoipa::path(
    get,
    path = "/contracts/{id}/advances/linkable-transactions",
    operation_id = "finance_contract_advance_linkable",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The contract's id"), LinkableTransactionsQuery),
    responses(
        (status = 200, description = "The entries that may be linked to the contract as its advance, the newest first: typed by hand in a bank or cash account, out for a purchase contract and in for a sale one, and not yet the money of an advance or of its return. An entry of payroll never comes", body = LinkableTransactionListBody),
        (status = 400, description = "Malformed id or query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create`, `transaction:read`, `contract:read` or `title:read`, or not a person on screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "`contract_advance_unavailable`; an invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn linkable(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<LinkableTransactionsQuery>,
) -> Result<Json<LinkableTransactionListBody>, UseCaseError> {
    let response =
        ListLinkableEntriesUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListLinkableEntriesRequest {
                    contract_id: id,
                    search: query.search,
                    page: query.page,
                    per_page: query.per_page,
                },
            )
            .await?;
    Ok(Json(LinkableTransactionListBody {
        data: response
            .data
            .iter()
            .map(|entry| LinkableTransactionData::of(entry, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    post,
    path = "/contracts/{id}/advances/link",
    operation_id = "finance_contract_advance_link",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The contract's id"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per link, sent again with every retry of the same request. For 7 days, the same key and body answer the advance the first request saved, and save nothing"),
    ),
    request_body = LinkContractAdvanceBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the advance the first request saved; nothing is saved", body = SavedContractAdvanceBody),
        (status = 201, description = "The advance, of the whole entry. The entry, its account and the reports stay as they were, so a closed month doesn't refuse it; `POST /contract-advances/{id}/reverse` unlinks it", body = SavedContractAdvanceBody),
        (status = 400, description = "Malformed id, body or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create`, `transaction:read`, `contract:read` or `title:read`, or not a person on screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract or entry in the company, or an entry of payroll the person may not see (`not_found`)", body = ErrorBody),
        (status = 409, description = "The contract or the entry changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`contract_advance_unavailable`; `contract_closed`; `transaction_not_linkable`: not one of the entries `linkable-transactions` answers, or one of a plantio; `advance_above_contract`: above what the contract is still worth, sent again with `confirm_above_contract`; `idempotency_key_reused`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn link(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<LinkContractAdvanceBody>,
) -> Result<(StatusCode, Json<SavedContractAdvanceBody>), UseCaseError> {
    let response = LinkAdvanceUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            LinkAdvanceRequest {
                contract_id: id,
                transaction_id: body.transaction_id,
                above_contract_confirmed: body.confirm_above_contract,
                retry,
            },
        )
        .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((status, Json(response.data.into())))
}

#[utoipa::path(
    post,
    path = "/titles/{id}/advance-deductions",
    operation_id = "finance_contract_advance_deduct",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The bill's id"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per deduction, sent again with every retry of the same request. For 7 days, the same key and body answer the bill as it is now, and save nothing"),
    ),
    request_body = DeductContractAdvanceBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the bill and the balance as they are now; nothing is saved", body = AdvanceDeductedBody),
        (status = 201, description = "Deducted today from the bill of a load or of a fixation of the contract, the oldest advance first: one offset (`contract_advance`) per advance, which settles the earliest due installment first; no account and no transaction. `POST /offsets/{id}/reverse` undoes each one", body = AdvanceDeductedBody),
        (status = 400, description = "Malformed id, body or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create`, `contract:read` or `title:read`, or not a person on screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such bill in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The bill changed since its `version`, or the advance was used or reversed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`contract_advance_unavailable`; `invalid` on `amount`: 0 or less, above the balance or above what the bill owes; `contract_advance_other_bill`: not the bill of a load or of a fixation of a contract; `contract_advance_bill_undone`; `title_reversed`; `title_has_settlements`: marked to be paid back to a person; in a closed month (`period_closed`); `idempotency_key_reused`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn deduct(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<DeductContractAdvanceBody>,
) -> Result<(StatusCode, Json<AdvanceDeductedBody>), UseCaseError> {
    let response = DeductAdvanceUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            DeductAdvanceRequest {
                title_id: id,
                version: body.version,
                amount: body.amount,
                retry,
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
        Json(AdvanceDeductedBody {
            data: AdvanceDeductedData {
                title_id: response.title_id,
                title_open_amount: response.open_amount,
                balance: response.balance,
            },
        }),
    ))
}

#[utoipa::path(
    post,
    path = "/contract-advances/{id}/reverse",
    operation_id = "finance_contract_advance_reverse",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The advance's id")),
    request_body = ReverseContractAdvanceBody,
    responses(
        (status = 200, description = "The advance, reversed and kept in the history: its transaction is removed, or stays in the account when it was only linked", body = SavedContractAdvanceBody),
        (status = 400, description = "Malformed id or body (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:delete`, `contract:read` or `title:read`, or not a person on screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such advance in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was used or reversed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `reason`, or on `account_id` (the account was removed: restore it before undoing); `contract_advance_in_use`: a live deduction or return of it; `contract_advance_reversed`; in a closed month (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reverse(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ReverseContractAdvanceBody>,
) -> Result<Json<SavedContractAdvanceBody>, UseCaseError> {
    let line = ReverseAdvanceUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            ReverseAdvanceRequest {
                id,
                reason: body.reason,
            },
        )
        .await?;
    Ok(Json(line.into()))
}

#[utoipa::path(
    post,
    path = "/contracts/{id}/advance-returns",
    operation_id = "finance_contract_advance_give_back",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The contract's id"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per return, sent again with every retry of the same request. For 7 days, the same key and body answer the advance as it is now, and save nothing"),
    ),
    request_body = GiveBackContractAdvanceBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the advance as it is now; nothing is saved", body = SavedContractAdvanceBody),
        (status = 201, description = "Given back, on an open or a closed contract: one ordinary transaction in the account, in the advance's category and against its direction, which takes from that category in the reports. Always of one advance, the oldest with a balance, which is the one answered", body = SavedContractAdvanceBody),
        (status = 400, description = "Malformed id, body or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create`, `contract:read` or `title:read`, or not a person on screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract or account in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The advance was used or reversed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`contract_advance_unavailable`; `invalid` on `amount` (0 or less, above the balance, or above what is left of the oldest advance), `returned_on` (before that advance too) or `account_id` (a card); in a closed month (`period_closed`); `idempotency_key_reused`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn give_back(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<GiveBackContractAdvanceBody>,
) -> Result<(StatusCode, Json<SavedContractAdvanceBody>), UseCaseError> {
    let response = GiveBackAdvanceUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            GiveBackAdvanceRequest {
                contract_id: id,
                account_id: body.account_id,
                amount: body.amount,
                returned_on: body.returned_on,
                retry,
            },
        )
        .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((status, Json(response.data.into())))
}

#[utoipa::path(
    post,
    path = "/contract-advance-returns/{id}/reverse",
    operation_id = "finance_contract_advance_undo_return",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The return's id, of `advances.items[].moves[]`")),
    request_body = ReverseContractAdvanceBody,
    responses(
        (status = 200, description = "The return, reversed and kept in the history: its transaction is removed and the balance comes back to the advance, which is answered", body = SavedContractAdvanceBody),
        (status = 400, description = "Malformed id or body (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:delete`, `contract:read` or `title:read`, or not a person on screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such return in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was reversed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `reason`, or on `account_id` (the account was removed: restore it before undoing); `contract_advance_return_reversed`; in a closed month (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn undo_return(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ReverseContractAdvanceBody>,
) -> Result<Json<SavedContractAdvanceBody>, UseCaseError> {
    let line = UndoReturnUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            UndoReturnRequest {
                id,
                reason: body.reason,
            },
        )
        .await?;
    Ok(Json(line.into()))
}
