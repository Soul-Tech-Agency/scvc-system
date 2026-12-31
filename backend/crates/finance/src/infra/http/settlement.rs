use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, PaymentCardData};
use super::intercompany_both_sides::{OneSide, one_side_refused};
use super::intercompany_not_charged::{OwnerDirectoryHandle, Owners};
use crate::application::repositories::traits::credit_card_repository::SettlementBill;
use crate::application::usecases::Labels;
use crate::application::usecases::settlement::get::{GetSettlementRequest, GetSettlementUseCase};
use crate::application::usecases::settlement::list::{
    ListSettlementsRequest, ListSettlementsUseCase,
};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::settlement::update::{
    UpdateSettlementRequest, UpdateSettlementUseCase,
};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveSettlementBody {
    /// Why, with line breaks if any. Kept with the reversal and in the audit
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
    /// `true`: a sale's money stays in the account as the customer's credit
    #[serde(default)]
    keep_as_credit: bool,
    /// `true`: another payment comes next; `false`: none. Required once the operation was undone
    to_correct: Option<bool>,
    /// One of the title's `payment_loads`
    load_sale_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterSettlementBody {
    title_id: Uuid,
    #[schema(example = 0)]
    version: Option<i64>,
    #[schema(example = 1)]
    installment_number: i16,
    account_id: Uuid,
    /// Paid with this card; `account_id`: the bank account a debit card debits now, or the credit card's own
    card_id: Option<Uuid>,
    /// Credit card only: in how many bills a payment falls, one when absent. What a receivable brings enters one bill whole, as a credit
    #[schema(minimum = 1, maximum = 99, example = 3)]
    installments: Option<i16>,
    #[schema(example = 1_098_000)]
    amount: i64,
    #[serde(default)]
    #[schema(example = 0)]
    interest: i64,
    #[serde(default)]
    #[schema(example = 0)]
    discount: i64,
    /// `settled_on` is the payment date: the day the money entered or left the account (PIX, bank transfer, boleto), as on the bank statement. It is never the invoice (NF-e) issue date nor the installment's due date. When the member has not given the payment date, ask for it; do not take it from a note. Tell the member, before the preview: "A data da baixa é a data do pagamento: o dia em que o dinheiro entrou ou saiu da conta (PIX, transferência, boleto), como no extrato do banco. Não é a data de emissão da nota nem o vencimento da parcela."
    #[schema(example = "2026-04-10")]
    settled_on: NaiveDate,
    /// Why there is interest or a discount; only with one of them
    adjustment_reason: Option<String>,
    /// On a broker's payable only: the commissions this payment settles. `amount` is their sum
    #[serde(default)]
    commissions: Vec<CommissionPaymentBody>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CommissionPaymentBody {
    commission_id: Uuid,
    /// Cents, above zero and at most what is still open of the commission
    #[schema(example = 5_000)]
    amount: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettlementOffsetData {
    id: Uuid,
    contract_id: Uuid,
    sale_id: Uuid,
}

/// SOC-22: a balance between two companies paid in both at once; it is undone only in both
#[derive(Debug, Serialize, ToSchema)]
pub struct SettlementBothSidesData {
    /// The id to undo it by, in `/intercompany-settlements/both-sides/{id}/reverse`
    id: Uuid,
    #[schema(example = "Fazenda Exemplo")]
    company_name: String,
}

/// ADR 0025 AC-11: a settlement paid with another company's account; the screen labels it "Paga
/// com a conta {account_name} da {company_name}"
#[derive(Debug, Serialize, ToSchema)]
pub struct SettlementIntercompanyData {
    payment_id: Uuid,
    /// The account's name as it was at the payment
    #[schema(example = "Cartão SCVC")]
    account_name: String,
    /// The account's company's name as it was at the payment
    #[schema(example = "Fazenda São Carlos")]
    company_name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettlementBillData {
    bill_id: Uuid,
    #[schema(example = 1)]
    installment: i16,
    #[schema(example = 40_000)]
    amount: i64,
    due_on: NaiveDate,
}

impl From<&SettlementBill> for SettlementBillData {
    fn from(bill: &SettlementBill) -> Self {
        Self {
            bill_id: bill.bill_id,
            installment: bill.installment,
            amount: bill.amount,
            due_on: bill.due_on,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettlementCardLabelData {
    id: Uuid,
    #[schema(example = "Cartão da Pessoa Exemplo")]
    name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettlementData {
    id: Uuid,
    title_id: Uuid,
    installment_number: i16,
    /// `payment`, `offset` (a barter compensation) or `intercompany` (paid with another company's offered account, ADR 0025)
    #[schema(example = "payment")]
    kind: String,
    #[schema(required = true)]
    account_id: Option<Uuid>,
    /// The account's name, also when the account was removed; `null` for an offset or when no account with this id exists in the company
    #[schema(required = true, example = "Caixa")]
    account_name: Option<String>,
    /// The card it was paid with (ADR 0053 D3), also when the card was removed; `null` without one
    #[schema(required = true)]
    card: Option<PaymentCardData>,
    /// Where each installment fell on a credit card's bills; empty without one
    bills: Vec<SettlementBillData>,
    #[schema(required = true)]
    offset: Option<SettlementOffsetData>,
    /// Kind `offset`: its offset's id, `null` otherwise
    #[schema(required = true)]
    offset_id: Option<Uuid>,
    /// Kind `offset`: its offset's purpose (`barter`, `encontro`, `not_charged`, `creditor_forgave`,
    /// `intercompany_not_charged`, `paid_by_other`, `intercompany_refund`, `credit_use`, `contract_advance`), `null` otherwise
    #[schema(required = true, example = "not_charged")]
    offset_purpose: Option<String>,
    /// Purpose `paid_by_other` only (ADR 0053): whose card paid it, also when the label was
    /// removed. "Pago com cartão de outra pessoa: {rótulo}"
    card_label: Option<SettlementCardLabelData>,
    /// A "Não cobrar" (`not_charged`, `creditor_forgave`, `intercompany_not_charged`): the screen's
    /// "Baixas" lists only the others (#140)
    not_charged: bool,
    /// Kind `intercompany` only (ADR 0025): `account_id` is `null`, the money left another company's account
    #[schema(required = true)]
    intercompany: Option<SettlementIntercompanyData>,
    /// Only on a live payment made in two companies at once: `DELETE /settlements/{id}` refuses it
    #[serde(skip_serializing_if = "Option::is_none")]
    both_sides: Option<SettlementBothSidesData>,
    amount: i64,
    interest: i64,
    discount: i64,
    net: i64,
    settled_on: NaiveDate,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
    /// Why the payment carries interest or a discount, when it was typed
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>)]
    adjustment_reason: Option<String>,
}

impl SettlementData {
    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn new(settlement: &Settlement, labels: &Labels) -> Self {
        Self {
            id: settlement.id(),
            title_id: settlement.title_id(),
            installment_number: settlement.installment_number(),
            kind: settlement.kind().as_str().to_string(),
            account_id: settlement.account_id(),
            account_name: settlement
                .account_id()
                .and_then(|id| labels.account(id))
                .map(str::to_string),
            card: labels
                .settlement_card(settlement.id())
                .map(PaymentCardData::from),
            bills: labels
                .settlement_bills(settlement.id())
                .iter()
                .map(SettlementBillData::from)
                .collect(),
            offset: settlement
                .offset_id()
                .and_then(|id| labels.offset(id))
                .and_then(|offset| {
                    Some(SettlementOffsetData {
                        id: offset.id(),
                        contract_id: offset.contract_id()?,
                        sale_id: offset.sale_id()?,
                    })
                }),
            offset_id: settlement.offset_id(),
            offset_purpose: settlement
                .offset_id()
                .and_then(|id| labels.offset(id))
                .map(|offset| offset.purpose().as_str().to_string()),
            card_label: settlement
                .offset_id()
                .and_then(|id| labels.offset_label(id))
                .map(|label| SettlementCardLabelData {
                    id: label.id,
                    name: label.name.clone(),
                }),
            not_charged: settlement
                .offset_id()
                .and_then(|id| labels.offset(id))
                .is_some_and(|offset| {
                    matches!(
                        offset.purpose(),
                        OffsetPurpose::NotCharged
                            | OffsetPurpose::CreditorForgave
                            | OffsetPurpose::IntercompanyNotCharged
                    )
                }),
            intercompany: settlement
                .intercompany_payment_id()
                .and_then(|id| labels.intercompany(id))
                .map(|view| SettlementIntercompanyData {
                    payment_id: view.id,
                    account_name: view.account_name.clone(),
                    company_name: view.other_company_name.clone(),
                }),
            both_sides: labels
                .both_sides(settlement.id())
                .map(|label| SettlementBothSidesData {
                    id: label.pair_id,
                    company_name: label.other_company_name.clone(),
                }),
            amount: settlement.amount(),
            interest: settlement.interest(),
            discount: settlement.discount(),
            net: settlement.net(),
            settled_on: settlement.settled_on(),
            created_at: settlement.created_at(),
            deleted_at: settlement.deleted_at(),
            adjustment_reason: settlement.adjustment_reason().map(str::to_string),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettlementBody {
    data: SettlementData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettlementListBody {
    data: Vec<SettlementData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SettlementListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    title_id: Option<Uuid>,
    account_id: Option<Uuid>,
    #[param(example = "2026-03-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    to: Option<NaiveDate>,
}

#[utoipa::path(
    post,
    path = "/settlements",
    operation_id = "finance_settlement_register",
    tag = "finance",
    description = "Registers a settlement (baixa) of an installment. The settlement date is the payment date (see `settled_on`).",
    security(("session" = []), ("integration_key" = [])),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per settlement, sent again with every retry of the same request. For 7 days, the same key and body answer the settlement the first request saved, and save nothing")),
    request_body = RegisterSettlementBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the settlement the first request saved, as it is now with `settlement:read`, and as it was registered without it; nothing is saved", body = SettlementBody),
        (status = 201, description = "The settlement; its transaction (amount + interest − discount, `in` for a receivable, `out` for a payable) is created with it. On a credit card a payment is a purchase in its bills, and a receipt is a credit on the bill of the date", body = SettlementBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The title, the account or the card doesn't exist in the company, or was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The title changed since `version`, or at the same time (`conflict`); `card_id` debits another account than `account_id`, or has another account of its own (`card_account_changed`)", body = ErrorBody),
        (status = 422, description = "More than the installment still owes (`settlement_exceeds_installment`); on a credit card, a date before it started (`card_before_start`), or its account sent without `card_id` (`card_has_bills`); the month closed, or the month of a bill already checked (`period_closed`); a date before the account's opening, or invalid data (`invalid`, with `field`); the `Idempotency-Key` already saved a record with another body (`idempotency_key_reused`), or the settlement was removed since (`idempotency_record_removed`); an open balance between two companies, off in this version (`settlement_one_side_only`): who can pay it in both does (`POST /intercompany-settlements/both-sides`), except with interest, a discount or a credit card, and a key or the assistant can't pay it", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    owners: Owners,
    one_side: OneSide,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterSettlementBody>,
) -> Result<(StatusCode, Json<SettlementBody>), UseCaseError> {
    let mut register =
        RegisterSettlementUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .with_adjustment_reason(body.adjustment_reason)
            .with_commissions(
                body.commissions
                    .iter()
                    .map(|mark| (mark.commission_id, mark.amount))
                    .collect(),
            );
    if let Some(Extension(OwnerDirectoryHandle(owners))) =
        owners.filter(|_| one_side_refused(one_side))
    {
        register = register.refusing_one_side(owners);
    }
    let response = register
        .handle(
            &actor,
            RegisterSettlementRequest {
                retry,
                title_id: body.title_id,
                version: body.version,
                installment_number: body.installment_number,
                account_id: body.account_id,
                card_id: body.card_id,
                installments: body.installments,
                amount: body.amount,
                interest: body.interest,
                discount: body.discount,
                settled_on: body.settled_on,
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
        Json(SettlementBody {
            data: SettlementData::new(&response.data, &response.labels),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/settlements",
    operation_id = "finance_settlement_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(SettlementListQuery),
    responses(
        (status = 200, description = "The company's settlements not removed, latest first (`settled_on`, `created_at`, then `id`); `from` and `to` are dates on `settled_on`, both included; `kind` is `payment` (with `account_id`) or `offset` (\"Compensado na troca\": no account, `offset` names the barter contract and the sale), and `account_id` never finds an offset", body = SettlementListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<SettlementListQuery>,
) -> Result<Json<SettlementListBody>, UseCaseError> {
    let response = ListSettlementsUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListSettlementsRequest {
                page: query.page,
                per_page: query.per_page,
                title_id: query.title_id,
                account_id: query.account_id,
                from: query.from,
                to: query.to,
            },
        )
        .await?;
    Ok(Json(SettlementListBody {
        data: response
            .data
            .iter()
            .map(|settlement| SettlementData::new(settlement, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/settlements/{id}",
    operation_id = "finance_settlement_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The settlement's id")),
    responses(
        (status = 200, description = "The settlement", body = SettlementBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such settlement in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<SettlementBody>, UseCaseError> {
    let response = GetSettlementUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetSettlementRequest { id })
        .await?;
    Ok(Json(SettlementBody {
        data: SettlementData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    delete,
    path = "/settlements/{id}",
    operation_id = "finance_settlement_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The settlement's id")),
    request_body = RemoveSettlementBody,
    responses(
        (status = 200, description = "The settlement, removed (estorno da baixa): its installment owes the amount again and its transaction is removed, except with `keep_as_credit`; an offset (`kind: offset`) is reversed whole", body = SettlementBody),
        (status = 400, description = "Malformed id or body (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:delete`, `keep_as_credit` without `transaction:read` or without a person on screen, or `no_money_moved` or `wrong_data` from an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such settlement in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The title changed at the same time (`conflict`) or, for the proof of a refund, an amount other than the payment's and `confirm_refund_amount` was not sent (`refund_proof_amount_differs`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `reason`: no reason, or only spaces; with `no_money_moved` or `wrong_data`, fewer than 10 characters; `invalid` on `no_money_moved` or `wrong_data`: with `keep_as_credit`, on an offset, or both together (on `wrong_data`); paid with another company's account (`settlement_intercompany`): reverse it with `DELETE /intercompany-payments/{id}`; paid with a credit card, on a bill that has a payment (`card_bill_has_payment`); paid with a customer's credit (`settlement_of_customer_credit`): undo the use in the credit; settled before the installment was marked to be paid back to a person (`installment_marked_for_reimbursement`); in a closed month (`period_closed`); `refund_proof_required`: no proof that the money came back (`POST /documents`, `refund=true`) nor `no_money_moved` or `wrong_data`, or `refund_proof_is_payment_proof`; `keep_as_credit`: `customer_credit_not_allowed` or `customer_credit_unavailable`; on the bill of an undone operation, `to_correct` absent (`invalid`) or `true` (`correction_of_undone_operation`, also on a broker's bill that falls with the payment); `load_sale_id` absent with `payment_loads` on the title, or not one of its loads (`invalid`); `invalid` on `account_id` (the account was removed: restore it before undoing)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<RemoveSettlementBody>>,
) -> Result<Json<SettlementBody>, UseCaseError> {
    let (reason, confirmed, no_money, wrong_data, keep, to_correct, load) = body
        .map(|ApiJson(body)| {
            (
                body.reason,
                body.confirm_refund_amount,
                body.no_money_moved,
                body.wrong_data,
                body.keep_as_credit,
                body.to_correct,
                body.load_sale_id,
            )
        })
        .unwrap_or_default();
    let response =
        RemoveSettlementUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .confirming_refund_amount(confirmed)
            .stating_no_money_moved(no_money)
            .stating_wrong_data(wrong_data)
            .keeping_as_credit(keep)
            .stating_correction(to_correct)
            .of_load(load)
            .handle(&actor, RemoveSettlementRequest { id, reason })
            .await?;
    Ok(Json(SettlementBody {
        data: SettlementData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    patch,
    path = "/settlements/{id}",
    operation_id = "finance_settlement_update",
    tag = "finance",
    description = "Always refused: a settlement (baixa) is never corrected. Reverse it with a reason (`DELETE /settlements/{id}`) and register another (`POST /settlements`). The route stays for screens of earlier versions, and ignores the body.",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The settlement's id")),
    responses(
        (status = 200, description = "Never: only what earlier versions answered", body = SettlementBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such settlement in the company, or it was reversed (`not_found`)", body = ErrorBody),
        (status = 422, description = "Always (`settlement_edit_ended`), or why this one could not be corrected: a barter offset (`settlement_is_offset`), paid with a credit card (`settlement_on_card`), with another company's account (`settlement_intercompany`) or on the bill of an undone operation (`correction_of_undone_operation`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<SettlementBody>, UseCaseError> {
    let Err(refused) = UpdateSettlementUseCase::new(finance.repositories.clone())
        .handle(&actor, UpdateSettlementRequest { id })
        .await;
    Err(refused)
}
