use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::usecases::partner_credit::give_back::{
    ReturnCreditRequest, ReturnCreditUseCase,
};
use crate::application::usecases::partner_credit::undo::{
    UndoCreditMoveRequest, UndoCreditMoveUseCase,
};
use crate::application::usecases::partner_credit::use_on_bill::{
    UseCreditRequest, UseCreditUseCase,
};
use crate::enterprise::entities::partner_credit::PartnerCreditMove;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UseCustomerCreditBody {
    /// A receivable of the same customer, with an open amount
    title_id: Uuid,
    /// The title's version the screen read
    #[schema(example = 3)]
    version: i64,
    /// Cents, above 0, at most the credit's balance and the title's open amount
    #[schema(example = 100_000, minimum = 1)]
    amount: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReturnCustomerCreditBody {
    /// The company's account the money leaves
    account_id: Uuid,
    /// Cents, above 0, at most the credit's balance
    #[schema(example = 100_000, minimum = 1)]
    amount: i64,
    /// Today (Brasília) or earlier, not before the money came in
    #[schema(example = "2026-12-14")]
    returned_on: NaiveDate,
    /// The proof of this return: a `refund` document of the credit's payment no live return uses
    refund_document_id: Uuid,
    /// The proof's amount is not this one and the person saw it
    #[serde(default)]
    confirm_refund_amount: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UndoCustomerCreditMoveBody {
    /// Trimmed; 10 to 200 characters
    #[schema(example = "Usado na conta errada", min_length = 10, max_length = 200)]
    reason: String,
    /// One of the title's `payment_loads`
    load_sale_id: Option<Uuid>,
}

/// What was used or returned; the title answers the credit's balance
#[derive(Debug, Serialize, ToSchema)]
pub struct CustomerCreditMoveData {
    id: Uuid,
    credit_id: Uuid,
    amount: i64,
    moved_on: NaiveDate,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CustomerCreditMoveBody {
    data: CustomerCreditMoveData,
}

impl From<PartnerCreditMove> for CustomerCreditMoveBody {
    fn from(entry: PartnerCreditMove) -> Self {
        Self {
            data: CustomerCreditMoveData {
                id: entry.id,
                credit_id: entry.credit_id,
                amount: entry.amount,
                moved_on: entry.moved_on,
            },
        }
    }
}

#[utoipa::path(
    post,
    path = "/partner-credits/{id}/use",
    operation_id = "finance_partner_credit_use",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The credit's id")),
    request_body = UseCustomerCreditBody,
    responses(
        (status = 201, description = "What was used: one offset (`credit_use`) dated today that settles the title, earliest due first; no account and no transaction", body = CustomerCreditMoveBody),
        (status = 400, description = "Malformed id or body (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create`, or not a person on screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such credit or title in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The title changed since its `version`, or the credit was used or returned at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`customer_credit_unavailable`; `invalid` on `amount`; `customer_credit_other_partner` (not a receivable of the same customer), `customer_credit_bill_undone`, `customer_credit_exceeded` (above the balance), `settlement_exceeds_installment` (above what is open); in a closed month (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn use_on_bill(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UseCustomerCreditBody>,
) -> Result<(StatusCode, Json<CustomerCreditMoveBody>), UseCaseError> {
    let entry = UseCreditUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            UseCreditRequest {
                credit_id: id,
                title_id: body.title_id,
                version: body.version,
                amount: body.amount,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, Json(entry.into())))
}

#[utoipa::path(
    post,
    path = "/partner-credits/{id}/return",
    operation_id = "finance_partner_credit_return",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The credit's id")),
    request_body = ReturnCustomerCreditBody,
    responses(
        (status = 201, description = "What was returned: one transaction (`credit_return`) out of the account, with the chosen proof", body = CustomerCreditMoveBody),
        (status = 400, description = "Malformed id or body (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:delete` or `transaction:read`, or not a person on screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such credit or account in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The credit was used or returned, or its proof changed, at the same time (`conflict`), or the proof's amount is another and `confirm_refund_amount` was not sent (`refund_proof_amount_differs`)", body = ErrorBody),
        (status = 422, description = "`customer_credit_unavailable`; `invalid` on `amount`, `returned_on` or `refund_document_id` (not attached to the credit's payment, or of another live return); `customer_credit_exceeded` (above the balance); `refund_proof_required`: no proof that the money was given back (`POST /documents`, `refund=true`, on the credit's `settlement_id`), or `refund_proof_is_payment_proof`; the account of a credit card (`card_has_bills`); in a closed month (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn give_back(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ReturnCustomerCreditBody>,
) -> Result<(StatusCode, Json<CustomerCreditMoveBody>), UseCaseError> {
    let entry = ReturnCreditUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            ReturnCreditRequest {
                credit_id: id,
                account_id: body.account_id,
                amount: body.amount,
                returned_on: body.returned_on,
                refund_document_id: body.refund_document_id,
                amount_confirmed: body.confirm_refund_amount,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, Json(entry.into())))
}

#[utoipa::path(
    delete,
    path = "/partner-credits/{id}/moves/{move_id}",
    operation_id = "finance_partner_credit_undo",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The credit's id"),
        ("move_id" = Uuid, Path, description = "The use's or the return's id"),
    ),
    request_body = UndoCustomerCreditMoveBody,
    responses(
        (status = 200, description = "What was undone: the bill owes the amount again, or the transaction is removed; the credit has the amount back", body = CustomerCreditMoveBody),
        (status = 400, description = "Malformed id or body (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:delete`, or not a person on screen (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such credit, or use or return of it, in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The title changed, or it was undone, at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `reason`, or on `account_id` (the account was removed: restore it before undoing); `customer_credit_move_undone`; in a closed month (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn undo(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath((id, move_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<UndoCustomerCreditMoveBody>,
) -> Result<Json<CustomerCreditMoveBody>, UseCaseError> {
    let entry = UndoCreditMoveUseCase::new(finance.repositories.clone())
        .of_load(body.load_sale_id)
        .handle(
            &actor,
            UndoCreditMoveRequest {
                credit_id: id,
                move_id,
                reason: body.reason,
            },
        )
        .await?;
    Ok(Json(entry.into()))
}
