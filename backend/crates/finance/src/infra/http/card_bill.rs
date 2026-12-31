use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::card::CardBillData;
use super::common::FinanceState;
use super::statement::month;
use super::transaction::TransactionIntercompanyData;
use crate::application::repositories::traits::credit_card_repository::{
    BillCarry, BillDetail, BillLine, BillPaymentView,
};
use crate::application::usecases::card::bill_to_close::{
    BillToClose, GetBillToCloseRequest, GetBillToCloseUseCase,
};
use crate::application::usecases::card::get_bill::{GetCardBillRequest, GetCardBillUseCase};
use crate::application::usecases::card::list_bills::{ListCardBillsRequest, ListCardBillsUseCase};
use crate::application::usecases::card::pay_bill::{PayCardBillRequest, PayCardBillUseCase};
use crate::application::usecases::card::purchase_bills::{
    GetPurchaseBillsRequest, GetPurchaseBillsResponse, GetPurchaseBillsUseCase,
};
use crate::application::usecases::card::remove_payment::{
    RemoveCardBillPaymentRequest, RemoveCardBillPaymentUseCase,
};
use crate::application::usecases::invalid;
use crate::enterprise::value_objects::calendar::format_date;

#[derive(Debug, Serialize, ToSchema)]
pub struct CardBillLineData {
    entry_id: Uuid,
    /// `opening` (already owed when the card started), `purchase`, `charge`, `credit` or `carry`
    #[schema(example = "purchase")]
    kind: String,
    /// "Pagamento de pessoal" for a payroll title or category, or a refund of one, without `payroll:read`
    #[schema(example = "Energia")]
    description: String,
    /// Of a payroll title or category, or a refund of one, whoever reads it
    payroll: bool,
    /// `null` for what was already owed when the card started and for the rest of another bill
    #[schema(required = true)]
    occurred_on: Option<NaiveDate>,
    #[schema(example = 2)]
    installment: i16,
    #[schema(example = 3)]
    installments: i64,
    #[schema(example = 40_000)]
    amount: i64,
    #[schema(required = true)]
    title_id: Option<Uuid>,
    #[schema(required = true)]
    settlement_id: Option<Uuid>,
    /// The payment of another company with this card
    intercompany: Option<TransactionIntercompanyData>,
    /// How many bills it was moved from the ones its date gives: -1, 0 or 1
    #[schema(example = 0)]
    shift: i16,
    reversed: bool,
}

/// The rest of the bill, taken to the next ones
#[derive(Debug, Serialize, ToSchema)]
pub struct CardBillCarryData {
    entry_id: Uuid,
    #[schema(example = 60_000)]
    amount: i64,
    #[schema(example = 1)]
    parts: i64,
    /// The due date of the first bill that received a part
    first_due_on: NaiveDate,
    reversed: bool,
}

impl From<BillCarry> for CardBillCarryData {
    fn from(carry: BillCarry) -> Self {
        Self {
            entry_id: carry.entry_id,
            amount: carry.amount,
            parts: carry.parts,
            first_due_on: carry.first_due_on,
            reversed: carry.reversed,
        }
    }
}

/// The rest of a bill says which bill it came from and, in more than one part, which part it is.
fn described(line: &BillLine) -> String {
    let Some(due_on) = line.carried_from else {
        return line
            .description
            .clone()
            .unwrap_or_else(|| "Valor já devido".to_string());
    };
    let from = format!("Saldo da fatura de {}", format_date(due_on));
    if line.installments > 1 {
        format!("{from} ({} de {})", line.installment, line.installments)
    } else {
        from
    }
}

impl From<BillLine> for CardBillLineData {
    fn from(line: BillLine) -> Self {
        Self {
            description: described(&line),
            payroll: line.payroll,
            entry_id: line.entry_id,
            kind: line.kind.as_str().to_string(),
            occurred_on: line.occurred_on,
            installment: line.installment,
            installments: line.installments,
            amount: line.amount,
            title_id: line.title_id,
            settlement_id: line.settlement_id,
            intercompany: line.intercompany.map(|(payment_id, company_name)| {
                TransactionIntercompanyData {
                    payment_id,
                    company_name,
                    refund_id: line.intercompany_refund_id,
                }
            }),
            shift: line.shift,
            reversed: line.reversed,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardBillPaymentData {
    id: Uuid,
    /// Without the interest
    amount: i64,
    /// The expense paid with it, 0 without one
    interest: i64,
    paid_on: NaiveDate,
    account_id: Uuid,
    #[schema(example = "Banco Exemplo")]
    account_name: String,
    reversed: bool,
    /// "Sem comprovante": a standing payment without a comprovante or recibo
    missing_receipt: bool,
    /// Documents exist that this member may not see, or a new one would be restricted for them (no Folha), as in the title
    documents_restricted: bool,
}

impl From<BillPaymentView> for CardBillPaymentData {
    fn from(payment: BillPaymentView) -> Self {
        Self {
            id: payment.id,
            amount: payment.amount,
            interest: payment.interest,
            paid_on: payment.paid_on,
            account_id: payment.account_id,
            account_name: payment.account_name,
            reversed: payment.reversed,
            missing_receipt: payment.missing_receipt,
            documents_restricted: payment.documents_restricted,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardBillPaymentBody {
    data: CardBillPaymentData,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PayCardBillBody {
    /// The bank or cash account that pays
    account_id: Uuid,
    /// Without the interest
    #[schema(example = 100_000)]
    amount: i64,
    /// What the screen showed as open: another value now answers 409, so nothing is paid twice
    #[schema(example = 100_000)]
    expected_open_amount: i64,
    /// The day the money left the account
    #[schema(example = "2026-02-05")]
    paid_on: NaiveDate,
    /// An expense of its own, beside the payment
    #[serde(default)]
    #[schema(example = 0)]
    interest: i64,
    /// Required with `interest`: an expense category
    interest_category_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardBillDetailData {
    bill: CardBillData,
    /// The purchases and the other entries, reversed ones included; `null` only for the
    /// assistant, on a bill with a payroll line
    #[schema(required = true)]
    lines: Option<Vec<CardBillLineData>>,
    /// `true` only for the assistant, on a bill with a payroll line
    lines_restricted: bool,
    /// Reversed ones included
    payments: Vec<CardBillPaymentData>,
    /// What was taken from this bill to the next ones, reversed ones included
    carries: Vec<CardBillCarryData>,
}

impl From<BillDetail> for CardBillDetailData {
    fn from(detail: BillDetail) -> Self {
        Self {
            bill: CardBillData::new(&detail.bill.figures, &detail.bill.card_name),
            lines: Some(detail.lines.into_iter().map(Into::into).collect()),
            lines_restricted: false,
            payments: detail.payments.into_iter().map(Into::into).collect(),
            carries: detail.carries.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardBillDetailBody {
    data: CardBillDetailData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardBillListBody {
    data: Vec<CardBillData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CardBillListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardBillToCloseData {
    #[schema(example = "2026-01")]
    month: String,
    closes_on: NaiveDate,
    total: i64,
    /// The credit received from the bill before
    credit_in: i64,
    /// What the printed bill must show: `total - credit_in`; it may be negative
    figure: i64,
    /// The entries dated from `closes_on` to the month's end: they are on a later bill
    not_printed: Vec<CardBillLineData>,
    not_printed_total: i64,
    /// The due date of the bill they are on
    #[schema(required = true)]
    not_printed_due_on: Option<NaiveDate>,
}

impl From<BillToClose> for CardBillToCloseData {
    fn from(bill: BillToClose) -> Self {
        Self {
            month: bill.month.format("%Y-%m").to_string(),
            closes_on: bill.closes_on,
            total: bill.total,
            credit_in: bill.credit_in,
            figure: bill.figure(),
            not_printed_total: bill.not_printed.iter().map(|line| line.amount).sum(),
            not_printed: bill.not_printed.into_iter().map(Into::into).collect(),
            not_printed_due_on: bill.not_printed_due_on,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardBillToCloseBody {
    data: CardBillToCloseData,
}

#[utoipa::path(
    get,
    path = "/cards/{id}/bills",
    operation_id = "finance_card_bill_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The credit card's id"), CardBillListQuery),
    responses(
        (status = 200, description = "The credit card's bills, latest first. A bill is what the card charges in a month; it is no expense", body = CardBillListBody),
        (status = 400, description = "Malformed id or query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such credit card in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<CardBillListQuery>,
) -> Result<Json<CardBillListBody>, UseCaseError> {
    let response = ListCardBillsUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            ListCardBillsRequest {
                card_id: id,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(CardBillListBody {
        data: response
            .data
            .iter()
            .map(|bill| CardBillData::new(&bill.figures, &bill.card_name))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/card-bills/{id}",
    operation_id = "finance_card_bill_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The bill's id")),
    responses(
        (status = 200, description = "The bill, its lines and its payments", body = CardBillDetailBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such bill in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<CardBillDetailBody>, UseCaseError> {
    let response = GetCardBillUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetCardBillRequest { id })
        .await?;
    Ok(Json(CardBillDetailBody {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    post,
    path = "/card-bills/{id}/payments",
    operation_id = "finance_card_bill_pay",
    tag = "finance",
    description = "Pays all or part of a credit card's bill from a bank or cash account. It is no expense: the purchases already are; only `interest` is one.",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The bill's id"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per payment, sent again with every retry of the same request. For 7 days, the same key and body answer the payment the first request saved, and save nothing"),
    ),
    request_body = PayCardBillBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the payment the first request saved, whatever the bill has open now; nothing is saved", body = CardBillPaymentBody),
        (status = 201, description = "The payment only, never the bill", body = CardBillPaymentBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The bill, the account or the category doesn't exist in the company, or was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "`expected_open_amount` is no longer what is open, or the card changed at the same time (`conflict`). Nothing written", body = ErrorBody),
        (status = 422, description = "More than what is open (`card_bill_overpaid`); a date before the card started (`card_before_start`) or in a closed month of the paying account (`period_closed`); an income category for the interest (`category_kind_mismatch`); or `invalid`, with `field`: `account_id` of a card, `interest` without `interest_category_id`, or a date before the account's opening; the `Idempotency-Key` already saved a record with another body (`idempotency_key_reused`), or the payment was undone since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn pay(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<PayCardBillBody>,
) -> Result<(StatusCode, Json<CardBillPaymentBody>), UseCaseError> {
    let response = PayCardBillUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            PayCardBillRequest {
                bill_id: id,
                account_id: body.account_id,
                amount: body.amount,
                paid_on: body.paid_on,
                expected_open_amount: body.expected_open_amount,
                interest: body.interest,
                interest_category_id: body.interest_category_id,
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
        Json(CardBillPaymentBody {
            data: response.data.into(),
        }),
    ))
}

#[utoipa::path(
    delete,
    path = "/card-bill-payments/{id}",
    operation_id = "finance_card_bill_payment_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The payment's id")),
    responses(
        (status = 204, description = "Reversed, with its interest: the bill owes the amount again"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such payment in the company, or already reversed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The payment or the card changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The paying account's month is closed (`period_closed`), a bill already checked would lose the credit this payment passed on (`card_credit_in_closed_bill`), the card was removed (`card_removed`), or `invalid` on `account_id` (the account was removed: restore it before undoing)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove_payment(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, UseCaseError> {
    RemoveCardBillPaymentUseCase::new(finance.repositories.clone())
        .handle(&actor, RemoveCardBillPaymentRequest { id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/accounts/{id}/bill-to-close/{month}",
    operation_id = "finance_card_bill_to_close",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The credit card's own account"),
        ("month" = String, Path, description = "The month, `yyyy-MM`", example = "2026-01"),
    ),
    responses(
        (status = 200, description = "What the owner compares with the printed bill before closing the month. Without a bill in the month, `total` is 0 and `credit_in` is what the last bill before it passes on. Nothing is written", body = CardBillToCloseBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner; an integration key; the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live account in the company, or one without bills (`not_found`)", body = ErrorBody),
        (status = 422, description = "`month` malformed or outside 2000 to 2100 (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn to_close(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath((account_id, month_text)): ApiPath<(Uuid, String)>,
) -> Result<Json<CardBillToCloseBody>, UseCaseError> {
    let month =
        month(&month_text).ok_or_else(|| invalid("month", "Informe o mês como aaaa-mm."))?;
    let response = GetBillToCloseUseCase::new(finance.repositories.clone())
        .handle(&actor, GetBillToCloseRequest { account_id, month })
        .await?;
    Ok(Json(CardBillToCloseBody {
        data: response.data.into(),
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CardPurchaseBillsQuery {
    /// What the card would pay, in cents: amount + interest − discount
    #[param(example = 120_000)]
    amount: i64,
    #[param(example = "2026-01-20")]
    settled_on: NaiveDate,
    /// 1 when absent
    #[param(minimum = 1, maximum = 99, example = 3)]
    installments: Option<i16>,
}

/// One installment and the bill it would enter
#[derive(Debug, Serialize, ToSchema)]
pub struct CardPurchaseBillData {
    #[schema(example = 1)]
    installment: i16,
    #[schema(example = "2026-01")]
    month: String,
    closes_on: NaiveDate,
    due_on: NaiveDate,
    #[schema(example = 40_000)]
    amount: i64,
    /// What the whole bill has open after the purchase, less the credit it receives; `null` without `title:read`
    #[schema(required = true, example = 40_000)]
    open_amount: Option<i64>,
    /// The bill holds something and nothing of it is open before the purchase
    paid: bool,
    /// The month was already checked against the printed bill: the purchase is refused
    closed: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardPurchaseBillsData {
    /// In installment order
    bills: Vec<CardPurchaseBillData>,
    /// `POST /settlements` would answer `period_closed`: a bill here is closed, or the month of
    /// `settled_on` is
    refused: bool,
    /// Later bills, out of the purchase, that the credit passed on no longer pays: each owes more after it. Empty without `title:read`
    reopened: Vec<CardReopenedBillData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardReopenedBillData {
    due_on: NaiveDate,
    /// What it has open after the purchase
    #[schema(example = 10_000)]
    open_amount: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardPurchaseBillsBody {
    data: CardPurchaseBillsData,
}

impl From<GetPurchaseBillsResponse> for CardPurchaseBillsData {
    fn from(response: GetPurchaseBillsResponse) -> Self {
        Self {
            bills: response
                .data
                .into_iter()
                .map(|bill| CardPurchaseBillData {
                    installment: bill.installment,
                    month: bill.month.format("%Y-%m").to_string(),
                    closes_on: bill.closes_on,
                    due_on: bill.due_on,
                    amount: bill.amount,
                    open_amount: bill.open_amount,
                    paid: bill.paid,
                    closed: bill.closed,
                })
                .collect(),
            refused: response.refused,
            reopened: response
                .reopened
                .into_iter()
                .map(|bill| CardReopenedBillData {
                    due_on: bill.due_on,
                    open_amount: bill.open_amount,
                })
                .collect(),
        }
    }
}

#[utoipa::path(
    get,
    path = "/cards/{id}/purchase-bills",
    operation_id = "finance_card_purchase_bills",
    tag = "finance",
    description = "The bills a purchase would enter, by the rule `POST /settlements` uses, before it is saved. Nothing is written, and nothing is held: the register checks again.",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The credit card's id"), CardPurchaseBillsQuery),
    responses(
        (status = 200, description = "One bill per installment", body = CardPurchaseBillsBody),
        (status = 400, description = "Malformed id or query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing the permission to record a payment, a lançamento, an input purchase or an employee payment (`settlement:create`, `transaction:create`, `input_purchase:create`, `employee_payment:create`) (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such card in the company, or a debit card (`not_found`)", body = ErrorBody),
        (status = 422, description = "A date before the card started (`card_before_start`), or `invalid`, with `field`: `amount`, or `installments` outside 1 to 99 or making one of less than R$ 0.01", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purchase_bills(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<CardPurchaseBillsQuery>,
) -> Result<Json<CardPurchaseBillsBody>, UseCaseError> {
    let response = GetPurchaseBillsUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            GetPurchaseBillsRequest {
                card_id: id,
                amount: query.amount,
                settled_on: query.settled_on,
                installments: query.installments,
            },
        )
        .await?;
    Ok(Json(CardPurchaseBillsBody {
        data: response.into(),
    }))
}
