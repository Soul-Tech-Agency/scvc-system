use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::common::FinanceState;
use super::contract_attachment::bad_request;
use super::settlement::SettlementBillData;
use crate::application::repositories::traits::credit_card_repository::EntryView;
use crate::application::usecases::card::carry::{CarryCardBillRequest, CarryCardBillUseCase};
use crate::application::usecases::card::charge::{
    CardEntryResponse, RegisterChargeRequest, RegisterChargeUseCase,
};
use crate::application::usecases::card::move_entry::{MoveCardEntryRequest, MoveCardEntryUseCase};
use crate::application::usecases::card::refund::{RegisterRefundRequest, RegisterRefundUseCase};
use crate::application::usecases::card::remove_entry::{
    RemoveCardEntryRequest, RemoveCardEntryUseCase,
};

#[derive(Debug, Serialize, ToSchema)]
pub struct CardEntryData {
    id: Uuid,
    card_id: Uuid,
    /// `purchase`, `charge`, `credit` or `carry`
    #[schema(example = "charge")]
    kind: String,
    /// `null` for the rest of another bill
    #[schema(required = true)]
    occurred_on: Option<NaiveDate>,
    /// In cents; negative for a refund
    #[schema(example = 4_500)]
    amount: i64,
    /// How many bills it was moved from the ones its date gives: -1, 0 or 1
    #[schema(example = 0)]
    shift: i16,
    /// The bills it is in, in installment order
    bills: Vec<SettlementBillData>,
}

impl From<EntryView> for CardEntryData {
    fn from(view: EntryView) -> Self {
        Self {
            id: view.entry.id,
            card_id: view.entry.card_id,
            kind: view.entry.kind.as_str().to_string(),
            occurred_on: view.occurred_on,
            amount: view.amount(),
            shift: view.entry.shift,
            bills: view.bills.iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CardEntryBody {
    data: CardEntryData,
}

fn saved(response: CardEntryResponse) -> (StatusCode, Json<CardEntryBody>) {
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    (
        status,
        Json(CardEntryBody {
            data: response.data.into(),
        }),
    )
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterCardChargeBody {
    #[schema(example = 4_500)]
    amount: i64,
    /// Its bill is found by this date
    #[schema(example = "2026-02-10")]
    occurred_on: NaiveDate,
    #[schema(example = "Anuidade")]
    description: String,
    /// An expense category
    category_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterCardRefundBody {
    #[schema(example = 10_000)]
    amount: i64,
    /// Its bill is found by this date, and the expense is lowered on it
    #[schema(example = "2026-01-28")]
    refunded_on: NaiveDate,
    /// The purchase or the charge refunded, of this card. Exactly one of `entry_id` and `category_id`
    entry_id: Option<Uuid>,
    /// For a credit with no purchase in the system: the expense category it lowers
    category_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveCardEntryBody {
    /// -1, 0 or 1 bill from the ones its date gives, whatever it is now; 0 undoes a move
    #[schema(example = 1)]
    shift: i16,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CarryCardBillBody {
    /// The next bills that receive an equal part each, the leftover cents on the first
    #[serde(default = "one")]
    #[schema(minimum = 1, maximum = 99, example = 1)]
    parts: i16,
    /// What the screen showed as open, all of it taken: another value now answers 409
    #[schema(example = 60_000)]
    expected_open_amount: i64,
}

fn one() -> i16 {
    1
}

#[utoipa::path(
    post,
    path = "/cards/{id}/charges",
    operation_id = "finance_card_charge_register",
    tag = "finance",
    description = "A charge printed on the bill (juros, anuidade, IOF): an expense on its date, in the bill of that date.",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The credit card's id"),
        ("Idempotency-Key" = Uuid, Header, description = "Required: a UUID per charge, sent again with every retry of the same request. For 7 days, the same key and body answer the charge the first request saved, and save nothing"),
    ),
    request_body = RegisterCardChargeBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the charge the first request saved, as it is now; nothing is saved", body = CardEntryBody),
        (status = 201, description = "Created", body = CardEntryBody),
        (status = 400, description = "Malformed request, or `Idempotency-Key` missing or malformed (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `transaction:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The credit card or the category doesn't exist in the company, or the category was removed, or is a payroll one and `payroll:read` is missing (`not_found`)", body = ErrorBody),
        (status = 409, description = "The card changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The card was removed (`card_removed`; `not_found` without `account:read` and `title:read`), a date before it started (`card_before_start`), a closed month or a bill already checked (`period_closed`), an income category (`category_kind_mismatch`), or `invalid`, with `field`; the `Idempotency-Key` already saved a record with another body (`idempotency_key_reused`), or the charge was reversed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn charge(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<RegisterCardChargeBody>,
) -> Result<Response, UseCaseError> {
    actor.require("transaction:create")?;
    let Some(retry) = retry else {
        return Ok(bad_request());
    };
    let response = RegisterChargeUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            RegisterChargeRequest {
                card_id: id,
                amount: body.amount,
                occurred_on: body.occurred_on,
                description: body.description,
                category_id: body.category_id,
                retry,
            },
        )
        .await?;
    Ok(saved(response).into_response())
}

#[utoipa::path(
    post,
    path = "/cards/{id}/refunds",
    operation_id = "finance_card_refund_register",
    tag = "finance",
    description = "A refund printed on the bill: a credit in the bill of its date that lowers the expense refunded on that date. It is no income, and the title paid stays paid.",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The credit card's id"),
        ("Idempotency-Key" = Uuid, Header, description = "Required: a UUID per refund, sent again with every retry of the same request. For 7 days, the same key and body answer the refund the first request saved, and save nothing"),
    ),
    request_body = RegisterCardRefundBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the refund the first request saved, as it is now; nothing is saved", body = CardEntryBody),
        (status = 201, description = "Created", body = CardEntryBody),
        (status = 400, description = "Malformed request, or `Idempotency-Key` missing or malformed (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `transaction:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The credit card, the category, or a live purchase or charge of this card doesn't exist in the company, or is a payroll one and `payroll:read` is missing (`not_found`)", body = ErrorBody),
        (status = 409, description = "The card changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The card was removed (`card_removed`; `not_found` without `account:read` and `title:read`), more than what is left of the purchase (`card_refund_over_purchase`), a date before the purchase (`invalid`), a date before the card started (`card_before_start`), a closed month or a bill already checked (`period_closed`), an income category (`category_kind_mismatch`), or `invalid`, with `field`: not exactly one of `entry_id` and `category_id`; the `Idempotency-Key` already saved a record with another body (`idempotency_key_reused`), or the refund was reversed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn refund(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<RegisterCardRefundBody>,
) -> Result<Response, UseCaseError> {
    actor.require("transaction:create")?;
    let Some(retry) = retry else {
        return Ok(bad_request());
    };
    let response = RegisterRefundUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            RegisterRefundRequest {
                card_id: id,
                amount: body.amount,
                refunded_on: body.refunded_on,
                entry_id: body.entry_id,
                category_id: body.category_id,
                retry,
            },
        )
        .await?;
    Ok(saved(response).into_response())
}

#[utoipa::path(
    post,
    path = "/card-entries/{id}/move",
    operation_id = "finance_card_entry_move",
    tag = "finance",
    description = "Moves a purchase, a charge or a refund, with all its installments, to the bill before or after the one its date gives. Its date, amount and expense don't change.",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The entry's id, as in the bill's lines")),
    request_body = MoveCardEntryBody,
    responses(
        (status = 200, description = "The entry in its bills; the same `shift` again writes nothing", body = CardEntryBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live purchase, charge or refund in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The entry or the card changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A bill it leaves has a payment (`card_bill_has_payment`), a bill it leaves or enters was already checked (`period_closed`), the card was removed (`card_removed`), or `shift` outside -1 to 1 (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn move_entry(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<MoveCardEntryBody>,
) -> Result<Json<CardEntryBody>, UseCaseError> {
    let response = MoveCardEntryUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            MoveCardEntryRequest {
                id,
                shift: body.shift,
            },
        )
        .await?;
    Ok(Json(CardEntryBody {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    delete,
    path = "/card-entries/{id}",
    operation_id = "finance_card_entry_remove",
    tag = "finance",
    description = "Reverses a charge, a refund, a lançamento on the card, or the rest of a bill with all its parts. What pays or receives a title is reversed by `DELETE /settlements/{id}`.",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The entry's id, as in the bill's lines")),
    responses(
        (status = 204, description = "Reversed: its lines stay in the bills, outside the totals"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `transaction:delete`, or `settlement:update` for the rest of a bill (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live charge, refund or rest in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The entry or the card changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "One of its bills has a payment (`card_bill_has_payment`), the charge has a refund (`card_purchase_has_refund`), one of its bills or its month is closed (`period_closed`), or the card was removed (`card_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, UseCaseError> {
    RemoveCardEntryUseCase::new(finance.repositories.clone())
        .handle(&actor, RemoveCardEntryRequest { id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/card-bills/{id}/carry",
    operation_id = "finance_card_bill_carry",
    tag = "finance",
    description = "Takes all that a closed bill has open to the next ones, in equal parts. No money moves and nothing is an expense.",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The bill's id"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per operation, sent again with every retry of the same request. For 7 days, the same key and body answer the entry the first request saved, and save nothing"),
    ),
    request_body = CarryCardBillBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the entry the first request saved; nothing is saved", body = CardEntryBody),
        (status = 201, description = "The entry with the parts in the bills that received them", body = CardEntryBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such bill in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "`expected_open_amount` is no longer what is open, or the card changed at the same time (`conflict`). Nothing written", body = ErrorBody),
        (status = 422, description = "The bill hasn't closed yet (`card_bill_open`), a bill that would receive a part was already checked (`period_closed`), the card was removed (`card_removed`), or `invalid`, with `field`: nothing open, or `parts` outside 1 to 99 or making one of less than R$ 0.01; the `Idempotency-Key` already saved a record with another body (`idempotency_key_reused`), or the entry was reversed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn carry(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<CarryCardBillBody>,
) -> Result<(StatusCode, Json<CardEntryBody>), UseCaseError> {
    let response = CarryCardBillUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            CarryCardBillRequest {
                bill_id: id,
                parts: body.parts,
                expected_open_amount: body.expected_open_amount,
                retry,
            },
        )
        .await?;
    Ok(saved(response))
}
