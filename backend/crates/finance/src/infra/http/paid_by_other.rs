use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiPath, ErrorBody, IdempotentJson};
use shared_kernel::idempotency::RequestKey;
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::usecases::paid_by_other::register::{
    PaidByOther, RegisterPaidByOtherRequest, RegisterPaidByOtherUseCase,
};
use crate::application::usecases::paid_by_other::undo::{
    UndoPaidByOtherRequest, UndoPaidByOtherUseCase,
};

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterPaidByOtherBody {
    /// The title's version as read
    #[schema(example = 0)]
    version: Option<i64>,
    #[schema(example = 1)]
    installment_number: i16,
    /// The day the other person paid
    paid_on: NaiveDate,
    /// Whether the company will pay that person back. No default: `false` settles the installment
    /// now, `true` keeps it open, owed to the person
    reimburse: bool,
    /// Whose card it was; required when `reimburse` is `false`, refused otherwise
    label_id: Option<Uuid>,
    /// The partner to pay back; required when `reimburse` is `true`, refused otherwise
    partner_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaidByOtherData {
    /// The settlement's `offset_id`, or the reimbursement's id
    id: Uuid,
    title_id: Uuid,
    installment_number: i16,
    paid_on: NaiveDate,
    reimburse: bool,
    #[schema(required = true)]
    label_id: Option<Uuid>,
    #[schema(required = true)]
    partner_id: Option<Uuid>,
    /// What was settled, all that was open; `null` when the company will pay it back
    #[schema(required = true, example = 9_000)]
    amount: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaidByOtherBody {
    data: PaidByOtherData,
}

#[utoipa::path(
    post,
    path = "/titles/{id}/paid-by-other",
    operation_id = "finance_title_paid_by_other_register",
    tag = "finance",
    description = "All that is open on one installment of a payable was paid by someone else (ADR 0053). With `reimburse: false`, the company will not pay it back: the installment is settled on `paid_on`, no account moves, and the expense counts once. With `reimburse: true`, nothing is settled: the installment is now owed to the partner, keeps the title's own partner for the supplier reports, and counts as paid when the company pays it.",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The title's id"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per record, sent again with every retry of the same request. For 7 days, the same key and body answer what the first request saved, and save nothing"),
    ),
    request_body = RegisterPaidByOtherBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: what the first request saved; nothing is saved", body = PaidByOtherBody),
        (status = 201, description = "Saved", body = PaidByOtherBody),
        (status = 400, description = "Malformed id, body or `Idempotency-Key`, `reimburse` missing, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:create`, or an integration key with `reimburse: false` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The title, the label or the partner doesn't exist in the company, or was removed; or a payroll title and the caller has no `payroll:read` (`not_found`)", body = ErrorBody),
        (status = 409, description = "The title changed since `version`, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Credit cards are not offered yet (`credit_cards_not_offered`); the month of `paid_on` is closed (`period_closed`); invalid data (`invalid`, with `field`): a date after today, no such installment, or a `label_id` or `partner_id` that doesn't go with `reimburse`; a receivable or an inter-company title (`paid_by_other_title`); nothing open (`installment_settled`); the installment is already owed to someone (`title_has_settlements`); a payroll or tax payment to be paid back (`reimbursement_origin_excluded`); the `Idempotency-Key` already saved a record with another body (`idempotency_key_reused`); what it saved was undone since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<RegisterPaidByOtherBody>,
) -> Result<(StatusCode, Json<PaidByOtherBody>), UseCaseError> {
    let usecase =
        RegisterPaidByOtherUseCase::new(finance.repositories.clone(), finance.ports.clone());
    saved(usecase, actor, id, body, retry).await
}

/// The route as it answers once credit cards are offered.
#[cfg(test)]
pub async fn register_offered(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    IdempotentJson(body, retry): IdempotentJson<RegisterPaidByOtherBody>,
) -> Result<(StatusCode, Json<PaidByOtherBody>), UseCaseError> {
    let usecase =
        RegisterPaidByOtherUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .offering_credit();
    saved(usecase, actor, id, body, retry).await
}

async fn saved(
    usecase: RegisterPaidByOtherUseCase,
    actor: Actor,
    id: Uuid,
    body: RegisterPaidByOtherBody,
    retry: Option<RequestKey>,
) -> Result<(StatusCode, Json<PaidByOtherBody>), UseCaseError> {
    let response = usecase
        .handle(
            &actor,
            RegisterPaidByOtherRequest {
                title_id: id,
                version: body.version,
                installment_number: body.installment_number,
                paid_on: body.paid_on,
                reimburse: body.reimburse,
                label_id: body.label_id,
                partner_id: body.partner_id,
                retry,
            },
        )
        .await?;
    let (label_id, partner_id, amount) = match response.data {
        PaidByOther::Label { label_id, amount } => (Some(label_id), None, Some(amount)),
        PaidByOther::Reimbursement { partner_id } => (None, Some(partner_id), None),
    };
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((
        status,
        Json(PaidByOtherBody {
            data: PaidByOtherData {
                id: response.id,
                title_id: id,
                installment_number: body.installment_number,
                paid_on: body.paid_on,
                reimburse: body.reimburse,
                label_id,
                partner_id,
                amount,
            },
        }),
    ))
}

#[utoipa::path(
    delete,
    path = "/titles/{id}/paid-by-other/{number}",
    operation_id = "finance_title_paid_by_other_undo",
    tag = "finance",
    description = "Undoes what `POST /titles/{id}/paid-by-other` saved on the installment: it is open again, owed to the title's own partner.",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The title's id"),
        ("number" = i16, Path, description = "The installment's number"),
    ),
    responses(
        (status = 204, description = "Undone; what was saved stays in the history"),
        (status = 400, description = "Malformed path (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `settlement:delete`, or an integration key and an installment that will not be paid back (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such title in the company, or nothing to undo on the installment; or a payroll title and the caller has no `payroll:read` (`not_found`)", body = ErrorBody),
        (status = 409, description = "The title changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The month of the payment is closed (`period_closed`); the company already paid something back (`reimbursement_has_payment`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn undo(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath((title_id, installment_number)): ApiPath<(Uuid, i16)>,
) -> Result<StatusCode, UseCaseError> {
    UndoPaidByOtherUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            UndoPaidByOtherRequest {
                title_id,
                installment_number,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
