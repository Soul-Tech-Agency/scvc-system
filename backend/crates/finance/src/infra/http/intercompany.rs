//! Payments with another company's offered account (ADR 0025 S1-B). Every route answers in the
//! active company's view: B, the expense's company, or A, the account's company.
use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::contract_attachment::bad_request;
use crate::application::repositories::traits::sharing_repository::PaymentView;
use crate::application::usecases::intercompany::list::{
    GetIntercompanyPaymentUseCase, ListIntercompanyPaymentsRequest, ListIntercompanyPaymentsUseCase,
};
use crate::application::usecases::intercompany::refund::{
    RegisterIntercompanyRefundRequest, RegisterIntercompanyRefundUseCase,
};
use crate::application::usecases::intercompany::register::{
    RegisterIntercompanyPaymentRequest, RegisterIntercompanyPaymentUseCase,
};
use crate::application::usecases::intercompany::remove::{
    RemoveIntercompanyPaymentRequest, RemoveIntercompanyPaymentUseCase,
};
use crate::application::usecases::intercompany::remove_refund::{
    RemoveIntercompanyRefundRequest, RemoveIntercompanyRefundUseCase,
};
use crate::application::usecases::sharing::Sharing;
use crate::enterprise::entities::intercompany_payment::PaymentSide;
use crate::enterprise::entities::intercompany_refund::IntercompanyRefund;

type SharingState = State<Arc<Sharing>>;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveIntercompanyPaymentBody {
    /// Why the payment is reversed: required, any text with line breaks. Kept with the reversal and in the audit of both companies
    #[schema(example = "Lançada em duplicidade.")]
    reason: String,
    /// `true`: reverses despite `refund_proof_amount_differs`
    #[serde(default)]
    confirm_refund_amount: bool,
    /// `true`: typed by mistake, no money moved: no proof is asked, `reason` takes 10 characters
    #[serde(default)]
    no_money_moved: bool,
    /// `true`: the payment exists, typed with wrong data: no proof is asked, `reason` takes 10 characters
    #[serde(default)]
    wrong_data: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterIntercompanyPaymentBody {
    /// A payable of the active company
    title_id: Uuid,
    #[schema(example = 1, minimum = 1)]
    installment_number: i16,
    /// An account offered to the active company (`GET /offered-accounts`)
    account_id: Uuid,
    /// Only on a credit card (`credit_card` in `GET /offered-accounts`): how many bills the payment falls in, one when absent
    #[schema(example = 3, minimum = 1)]
    installments: Option<i16>,
    #[schema(example = 125_000, minimum = 1)]
    amount: i64,
    #[serde(default)]
    #[schema(example = 0, minimum = 0)]
    interest: i64,
    #[serde(default)]
    #[schema(example = 0, minimum = 0)]
    discount: i64,
    /// The payment date: the day the money left the other company's account
    #[schema(example = "2026-11-11")]
    settled_on: NaiveDate,
    /// The title's version the client read; different answers 409
    #[schema(example = 3)]
    version: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IntercompanyExpenseData {
    settlement_id: Uuid,
    title_id: Uuid,
    #[schema(example = 1)]
    installment_number: i16,
    /// The inter-company payable to the account's company
    payable_title_id: Uuid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IntercompanyAccountData {
    account_id: Uuid,
    transaction_id: Uuid,
    /// The inter-company receivable from the expense's company
    receivable_title_id: Uuid,
}

/// One shape, two views: `side` `expense` (B) carries the settlement, the title and the payable;
/// `account` (A) the transaction and the receivable, and the B title's description only
#[derive(Debug, Serialize, ToSchema)]
pub struct IntercompanyPaymentData {
    id: Uuid,
    #[schema(example = "expense")]
    side: String,
    /// The other company's name as it was at the payment
    #[schema(example = "Fazenda São Carlos")]
    other_company_name: String,
    /// The account's name as it was at the payment
    #[schema(example = "Cartão SCVC")]
    account_name: String,
    /// The B title's description; "Pagamento de pessoal" to who can't see the payroll it pays
    #[schema(example = "Peças do secador")]
    description: String,
    /// Side `expense` only (from B's settlement); `null` on side `account`
    #[schema(required = true, example = 125_000)]
    amount: Option<i64>,
    #[schema(required = true, example = 0)]
    interest: Option<i64>,
    #[schema(required = true, example = 0)]
    discount: Option<i64>,
    /// `amount + interest - discount`; the only amount A sees
    #[schema(example = 125_000)]
    net: i64,
    #[schema(example = "2026-11-11")]
    settled_on: NaiveDate,
    other_company_purged: bool,
    reversed: bool,
    /// Only on side `expense`
    #[schema(required = true)]
    expense: Option<IntercompanyExpenseData>,
    /// Only on side `account`
    #[schema(required = true)]
    account: Option<IntercompanyAccountData>,
    created_at: DateTime<Utc>,
    /// Paid with a credit card, so it may be refunded, also after the account is no longer offered; nothing else of the card is shown. False once the card's company was deleted
    credit_card: bool,
    /// The live refunds, by date; only a payment with a credit card has them
    refunds: Vec<IntercompanyRefundData>,
    /// Only `true`: a payroll line, for who may not see it; the description is "Pagamento de pessoal" and both sides are `null`
    #[serde(skip_serializing_if = "Option::is_none")]
    payroll_hidden: Option<bool>,
}

/// A refund of what was paid with the other company's credit card, the same for both companies
#[derive(Debug, Serialize, ToSchema)]
pub struct IntercompanyRefundData {
    id: Uuid,
    payment_id: Uuid,
    #[schema(example = 10_000)]
    amount: i64,
    /// How much of it lowered the debt between the companies
    #[schema(example = 3_000)]
    reduced_amount: i64,
    /// The rest, which the account's company came to owe to the expense's
    #[schema(example = 7_000)]
    owed_amount: i64,
    #[schema(example = "2026-02-10")]
    refunded_on: NaiveDate,
    created_at: DateTime<Utc>,
}

impl From<IntercompanyRefund> for IntercompanyRefundData {
    fn from(refund: IntercompanyRefund) -> Self {
        Self {
            id: refund.id,
            payment_id: refund.payment_id,
            amount: refund.amount,
            reduced_amount: refund.reduced_amount,
            owed_amount: refund.amount - refund.reduced_amount,
            refunded_on: refund.refunded_on,
            created_at: refund.created_at,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IntercompanyRefundBody {
    data: IntercompanyRefundData,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterIntercompanyRefundBody {
    #[schema(example = 10_000, minimum = 1)]
    amount: i64,
    /// The day the bank printed it, not before the payment
    #[schema(example = "2026-02-10")]
    refunded_on: NaiveDate,
}

impl From<PaymentView> for IntercompanyPaymentData {
    fn from(view: PaymentView) -> Self {
        Self {
            id: view.id,
            side: view.side.as_str().to_string(),
            other_company_name: view.other_company_name,
            account_name: view.account_name,
            description: view.description,
            amount: view.expense.map(|expense| expense.amount),
            interest: view.expense.map(|expense| expense.interest),
            discount: view.expense.map(|expense| expense.discount),
            net: view.net,
            settled_on: view.settled_on,
            other_company_purged: view.other_company_purged,
            reversed: view.reversed,
            expense: view.expense.map(|expense| IntercompanyExpenseData {
                settlement_id: expense.settlement_id,
                title_id: expense.title_id,
                installment_number: expense.installment_number,
                payable_title_id: expense.payable_title_id,
            }),
            account: view.account.map(|account| IntercompanyAccountData {
                account_id: account.account_id,
                transaction_id: account.transaction_id,
                receivable_title_id: account.receivable_title_id,
            }),
            created_at: view.created_at,
            credit_card: view.credit_card,
            refunds: view.refunds.into_iter().map(Into::into).collect(),
            payroll_hidden: view.payroll_hidden.then_some(true),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IntercompanyPaymentBody {
    data: IntercompanyPaymentData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IntercompanyPaymentListBody {
    data: Vec<IntercompanyPaymentData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PaymentSideQuery {
    Expense,
    Account,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct IntercompanyPaymentListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    /// `expense` (the active company paid) or `account` (its account paid)
    #[param(value_type = Option<String>, example = "expense")]
    side: Option<PaymentSideQuery>,
    #[param(example = "2026-11-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-11-30")]
    to: Option<NaiveDate>,
}

#[utoipa::path(
    post,
    path = "/intercompany-payments",
    operation_id = "finance_intercompany_payment_register",
    tag = "finance",
    description = "Pays a payable of the active company (B) with an account another company (A) offered to it. One commit: B's settlement (kind `intercompany`), A's `Out` of `net` on that account, A's inter-company receivable and B's inter-company payable of `net`, due `settled_on`; audited in both companies. No refusal shows the other company's data.",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per payment, sent again with every retry of the same request. For 7 days, the same key and body answer the payment the first request saved, and save nothing")),
    request_body = RegisterIntercompanyPaymentBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the payment the first request saved in B's view; nothing is saved", body = IntercompanyPaymentBody),
        (status = 201, description = "The payment in B's view", body = IntercompanyPaymentBody),
        (status = 400, description = "Malformed body or `Idempotency-Key`, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create` or `shared_account:use`, or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The title is not the active company's; or the account was never offered to the active company: an own account, a forged id, a company with no link (`not_found`)", body = ErrorBody),
        (status = 409, description = "The title's version changed: another settlement of the same installment (`conflict`)", body = ErrorBody),
        (status = 422, description = "A receivable (`intercompany_payable_only`); an inter-company title (`intercompany_title_own_account`); the offer withdrawn, its link removed, the account or the other company removed, or the two companies no longer share an owner (`account_not_offered`, one body for all); a credit card while they are not offered yet (`credit_cards_not_offered`); a date before the account's opening (`invalid`, field `settled_on`, without the date); more than the installment owes (`settlement_exceeds_installment`); invalid amounts or installment (`invalid`); `installments` on an account that isn't a credit card, or out of range (`invalid`); what the other company's credit card refuses, whatever the reason (`card_unavailable_in_other_company`); the month of `settled_on` closed in the paying company or, unless the account is a credit card, in the account's company (`period_closed`); the `Idempotency-Key` already saved a record with another body (`idempotency_key_reused`), or the payment was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(sharing): SharingState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterIntercompanyPaymentBody>,
) -> Result<(StatusCode, Json<IntercompanyPaymentBody>), UseCaseError> {
    let response = RegisterIntercompanyPaymentUseCase::new(Sharing::clone(&sharing))
        .handle(
            &actor,
            RegisterIntercompanyPaymentRequest {
                retry,
                title_id: body.title_id,
                installment_number: body.installment_number,
                account_id: body.account_id,
                installments: body.installments,
                amount: body.amount,
                interest: body.interest,
                discount: body.discount,
                settled_on: body.settled_on,
                version: body.version,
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
        Json(IntercompanyPaymentBody {
            data: response.data.into(),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/intercompany-payments",
    operation_id = "finance_intercompany_payment_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(IntercompanyPaymentListQuery),
    responses(
        (status = 200, description = "The payments where the active company is either side, reversed ones included, each in that side's view; `settled_on` DESC, `created_at` DESC, `id` DESC; `from` and `to` on `settled_on`, both included", body = IntercompanyPaymentListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or a `to` before `from` (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(sharing): SharingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<IntercompanyPaymentListQuery>,
) -> Result<Json<IntercompanyPaymentListBody>, UseCaseError> {
    let response = ListIntercompanyPaymentsUseCase::new(Sharing::clone(&sharing))
        .handle(
            &actor,
            ListIntercompanyPaymentsRequest {
                page: query.page,
                per_page: query.per_page,
                side: query.side.map(|side| match side {
                    PaymentSideQuery::Expense => PaymentSide::Expense,
                    PaymentSideQuery::Account => PaymentSide::Account,
                }),
                from: query.from,
                to: query.to,
            },
        )
        .await?;
    Ok(Json(IntercompanyPaymentListBody {
        data: response.data.into_iter().map(Into::into).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/intercompany-payments/{id}",
    operation_id = "finance_intercompany_payment_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The payment's id")),
    responses(
        (status = 200, description = "The payment in the active company's view", body = IntercompanyPaymentBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Neither side is the active company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(sharing): SharingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<IntercompanyPaymentBody>, UseCaseError> {
    let view = GetIntercompanyPaymentUseCase::new(Sharing::clone(&sharing))
        .handle(&actor, id)
        .await?;
    Ok(Json(IntercompanyPaymentBody { data: view.into() }))
}

#[utoipa::path(
    delete,
    path = "/intercompany-payments/{id}",
    operation_id = "finance_intercompany_payment_remove",
    tag = "finance",
    description = "Estorno, answered by the active company's side. Side expense (B): `settlement:delete` and `shared_account:use`. Side account (A): an owner of A only (no permission grants it). One commit removes B's settlement (its installment is open again), A's transaction and both inter-company titles; audited in both companies with the side that reversed. Allowed after the offer was withdrawn or the link removed.",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The payment's id")),
    request_body = RemoveIntercompanyPaymentBody,
    responses(
        (status = 204, description = "Reversed"),
        (status = 400, description = "Malformed id or body (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Side expense without `settlement:delete` or `shared_account:use`; side account and not an owner; an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Not a payment of the active company, or already reversed (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time (`conflict`) or, for the proof of a refund, an amount other than the payment's and `confirm_refund_amount` was not sent (`refund_proof_amount_differs`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `reason`: no reason, or only spaces; with `no_money_moved` or `wrong_data`, fewer than 10 characters; `invalid` on `wrong_data`: together with `no_money_moved`; the other company was purged (`intercompany_payment_side_purged`); side expense only: the two companies no longer share an owner (`account_not_offered`); an inter-company title has a settlement (`intercompany_title_has_settlements`); a refund stands (`card_purchase_has_refund`); settled before the installment was marked to be paid back to a person (`installment_marked_for_reimbursement`); the month of the payment closed in the paying company or, unless it was paid with a credit card, in the account's company (`period_closed`); side expense: what the card refuses, whatever the reason (`card_unavailable_in_other_company`); side account: a bill with a payment (`card_bill_has_payment`) or the card removed (`card_removed`); `invalid` on `account_id` (the account was removed: restore it before undoing); `refund_proof_required`: no proof that the money came back nor `no_money_moved` or `wrong_data`, or `refund_proof_is_payment_proof`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(sharing): SharingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<RemoveIntercompanyPaymentBody>>,
) -> Result<StatusCode, UseCaseError> {
    let (reason, confirmed, no_money, wrong_data) = body
        .map(|ApiJson(body)| {
            (
                body.reason,
                body.confirm_refund_amount,
                body.no_money_moved,
                body.wrong_data,
            )
        })
        .unwrap_or_default();
    RemoveIntercompanyPaymentUseCase::new(Sharing::clone(&sharing))
        .confirming_refund_amount(confirmed)
        .stating_no_money_moved(no_money)
        .stating_wrong_data(wrong_data)
        .handle(&actor, RemoveIntercompanyPaymentRequest { id, reason })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/intercompany-payments/{id}/refunds",
    operation_id = "finance_intercompany_refund_register",
    tag = "finance",
    description = "A refund printed on the other company's card bill, recorded by either side in one commit: a credit on the card's bill of its date, no income in either company; the expense's company's expense lowered on that date; the debt between the two lowered on both sides by the smaller open amount; and, for what is left, an account the card's company owes to the expense's, due on the refund date.",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The payment's id"),
        ("Idempotency-Key" = Uuid, Header, description = "Required: a UUID per refund, sent again with every retry of the same request. For 7 days, the same key and body answer the refund the first request saved, and save nothing"),
    ),
    request_body = RegisterIntercompanyRefundBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the refund the first request saved; nothing is saved", body = IntercompanyRefundBody),
        (status = 201, description = "Created", body = IntercompanyRefundBody),
        (status = 400, description = "Malformed request, or `Idempotency-Key` missing or malformed (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Side expense without `settlement:create` or `shared_account:use`, or not an owner once the account is no longer offered; side account and not an owner; an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Not a live payment of the active company (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Credit cards are not offered yet (`credit_cards_not_offered`); the other company was purged (`intercompany_payment_side_purged`); side expense: the companies no longer share an owner (`account_not_offered`); a payment without a credit card (`intercompany_refund_card_only`); an invalid amount or a date before the payment (`invalid`); more than what is left of the payment (`card_refund_over_purchase`); the month of the refund closed in the expense's company (`period_closed`); side expense: what the card refuses, whatever the reason (`card_unavailable_in_other_company`); side account: the card closed for the date (`period_closed`) or removed (`card_removed`); the `Idempotency-Key` already saved a record with another body (`idempotency_key_reused`), or the refund was reversed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn refund(
    State(sharing): SharingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<RegisterIntercompanyRefundBody>,
) -> Result<Response, UseCaseError> {
    let Some(retry) = retry else {
        return Ok(bad_request());
    };
    let response = RegisterIntercompanyRefundUseCase::new(Sharing::clone(&sharing))
        .handle(
            &actor,
            RegisterIntercompanyRefundRequest {
                payment_id: id,
                amount: body.amount,
                refunded_on: body.refunded_on,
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
        Json(IntercompanyRefundBody {
            data: response.data.into(),
        }),
    )
        .into_response())
}

#[utoipa::path(
    delete,
    path = "/intercompany-refunds/{id}",
    operation_id = "finance_intercompany_refund_remove",
    tag = "finance",
    description = "Takes back every part of a refund between two companies, on both sides, in one commit.",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The refund's id")),
    responses(
        (status = 204, description = "Reversed"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Side expense without `settlement:delete` or `shared_account:use`, or not an owner once the account is no longer offered; side account and not an owner; an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Not a refund of the active company, or already reversed (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The other company was purged (`intercompany_payment_side_purged`); side expense: the companies no longer share an owner (`account_not_offered`); what the refund left to pay has a settlement (`intercompany_title_has_settlements`); the month of the refund closed in the expense's company (`period_closed`); side expense: what the card refuses, whatever the reason (`card_unavailable_in_other_company`); side account: a bill with a payment (`card_bill_has_payment`), the card closed for the date (`period_closed`) or removed (`card_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove_refund(
    State(sharing): SharingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, UseCaseError> {
    RemoveIntercompanyRefundUseCase::new(Sharing::clone(&sharing))
        .handle(&actor, RemoveIntercompanyRefundRequest { id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
