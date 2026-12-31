use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::Actor;
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody, IdempotentJson};
use utoipa::ToSchema;
use uuid::Uuid;

use super::common::Finance;
use super::title::TitleDetailData;
use crate::application::usecases::not_charged::preview::{
    ClosedInstallment, NotChargedPreview, PreviewNotChargedUseCase, PreviewedCommission,
};
use crate::application::usecases::not_charged::register::{
    RegisterNotChargedRequest, RegisterNotChargedUseCase,
};
use crate::application::usecases::not_charged::reverse::{
    ReverseOffsetRequest, ReverseOffsetUseCase, may_reverse,
};
use crate::application::usecases::not_charged::token::PreviewKey;
use crate::application::usecases::not_charged::{NotChargedInput, require_owner};

pub struct NotChargedHttp {
    pub finance: Finance,
    pub key: PreviewKey,
}

type NotChargedState = State<Arc<NotChargedHttp>>;

/// One title, one request: no list, no batch, no channel
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NotChargedBody {
    /// Cents, above 0 and at most what is open
    #[schema(example = 120_000, minimum = 1)]
    amount: i64,
    /// Today (Brasília) or earlier, not before the title's issue date
    #[schema(example = "2026-12-14")]
    settled_on: NaiveDate,
    /// Trimmed (Unicode spaces too); 10 to 200 characters; no control character
    #[schema(
        example = "Combinado com o dono: este serviço não será cobrado.",
        min_length = 10,
        max_length = 200
    )]
    reason: String,
    /// The title's version the screen read
    #[schema(example = 7)]
    version: i64,
    /// "Estornar a comissão também?": `true` takes back the whole broker's commission of a sale's bill
    #[serde(default)]
    reverse_commission: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterNotChargedBody {
    #[schema(example = 120_000, minimum = 1)]
    amount: i64,
    #[schema(example = "2026-12-14")]
    settled_on: NaiveDate,
    #[schema(
        example = "Combinado com o dono: este serviço não será cobrado.",
        min_length = 10,
        max_length = 200
    )]
    reason: String,
    #[schema(example = 7)]
    version: i64,
    /// The token of the preview just shown
    preview_token: String,
    /// "Estornar a comissão também?": `true` takes back the whole broker's commission of a sale's bill
    #[serde(default)]
    reverse_commission: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReverseOffsetBody {
    /// The reason of the reversal, 10 to 200 characters
    #[schema(
        example = "Lançado na conta errada.",
        min_length = 10,
        max_length = 200
    )]
    reason: String,
    /// The title's version
    #[schema(example = 8)]
    version: i64,
    /// One of the offset's titles: the one `version` belongs to. Required for an encontro
    #[serde(default)]
    title_id: Option<Uuid>,
    /// One of the title's `payment_loads`
    load_sale_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NotChargedPreviewTitleData {
    id: Uuid,
    #[schema(example = "receivable")]
    kind: String,
    #[schema(example = "manual")]
    origin: String,
    description: String,
    #[schema(required = true)]
    partner_id: Option<Uuid>,
    #[schema(required = true)]
    partner_name: Option<String>,
    issued_on: NaiveDate,
    amount: i64,
    open_amount: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NotChargedInstallmentData {
    number: i16,
    due_on: NaiveDate,
    open_amount: i64,
    closes: i64,
}

impl From<&ClosedInstallment> for NotChargedInstallmentData {
    fn from(closed: &ClosedInstallment) -> Self {
        Self {
            number: closed.number,
            due_on: closed.due_on,
            open_amount: closed.open_amount,
            closes: closed.closes,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NotChargedLiveCommissionData {
    commission_id: Uuid,
    #[schema(required = true, example = "Corretor Exemplo")]
    broker_name: Option<String>,
    /// Cents; `null` while it has no value
    #[schema(required = true, example = 7_000)]
    value: Option<i64>,
    /// What the broker was already paid of it
    #[schema(example = 0)]
    paid: i64,
}

/// The bill owed to the broker, before and after the commission is taken back
#[derive(Debug, Serialize, ToSchema)]
pub struct NotChargedBrokerPayableData {
    title_id: Uuid,
    amount_before: i64,
    amount_after: i64,
    settled: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NotChargedCommissionData {
    /// Whether the title is the bill of a sale with a live broker's commission: the screen then
    /// asks "Estornar a comissão também?"
    present: bool,
    commissions: Vec<NotChargedLiveCommissionData>,
    /// `null` unless `reverse_commission` was sent
    #[schema(required = true)]
    payable: Option<NotChargedBrokerPayableData>,
    /// The part already paid, proposed as a debit of the broker; `null` when there is none or
    /// `reverse_commission` was not sent. Nothing is collected from the broker by itself, unless
    /// `broker_debit_confirms`
    #[schema(required = true)]
    broker_debit_proposed: Option<i64>,
    /// Confirming also makes the broker's debit a receivable due today; `false` or missing: it is
    /// only proposed
    #[schema(required = false)]
    broker_debit_confirms: bool,
}

impl From<PreviewedCommission> for NotChargedCommissionData {
    fn from(commission: PreviewedCommission) -> Self {
        Self {
            present: !commission.commissions.is_empty(),
            commissions: commission
                .commissions
                .into_iter()
                .map(|(live, broker_name)| NotChargedLiveCommissionData {
                    commission_id: live.id,
                    broker_name,
                    value: live.value,
                    paid: live.paid,
                })
                .collect(),
            payable: commission
                .payable
                .map(|payable| NotChargedBrokerPayableData {
                    title_id: payable.title_id,
                    amount_before: payable.amount_before,
                    amount_after: payable.amount_after,
                    settled: payable.settled,
                }),
            broker_debit_proposed: commission.broker_debit_proposed,
            broker_debit_confirms: commission.broker_debit_confirms,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NotChargedPreviewData {
    title: NotChargedPreviewTitleData,
    #[schema(example = "not_charged")]
    purpose: String,
    amount: i64,
    open_after: i64,
    installments: Vec<NotChargedInstallmentData>,
    settled_on: NaiveDate,
    reason: String,
    commission: NotChargedCommissionData,
    /// 15 minutes; `null` on an assistant connection
    #[schema(required = true)]
    preview_token: Option<String>,
}

impl From<NotChargedPreview> for NotChargedPreviewData {
    fn from(preview: NotChargedPreview) -> Self {
        Self {
            title: NotChargedPreviewTitleData {
                id: preview.title.id(),
                kind: preview.title.kind().as_str().to_string(),
                origin: preview.title.origin().kind().as_str().to_string(),
                description: preview.title.description().to_string(),
                partner_id: preview
                    .title
                    .partner_id()
                    .filter(|_| preview.partner_name.is_some()),
                partner_name: preview.partner_name,
                issued_on: preview.issued_on,
                amount: preview.title.amount(),
                open_amount: preview.title.open_amount(),
            },
            purpose: preview.purpose.as_str().to_string(),
            amount: preview.amount,
            open_after: preview.open_after,
            installments: preview
                .installments
                .iter()
                .map(NotChargedInstallmentData::from)
                .collect(),
            settled_on: preview.settled_on,
            reason: preview.reason,
            commission: preview.commission.into(),
            preview_token: preview.preview_token,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NotChargedPreviewBody {
    data: NotChargedPreviewData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NotChargedTitleBody {
    data: TitleDetailData,
}

#[utoipa::path(
    post,
    path = "/titles/{id}/not-charged/preview",
    operation_id = "finance_title_not_charged_preview",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The title's id")),
    request_body = NotChargedBody,
    responses(
        (status = 200, description = "Writes nothing. The title, the amount not charged, what stays open, the installments it closes (oldest due date first), the reason as it will be stored, the broker's commission of a sale's bill (with `reverse_commission`, also what its reversal does to the broker's bill and the debit it proposes), and the `preview_token` to send on the register (`null` on an assistant connection)", body = NotChargedPreviewBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner of the active company, or an integration key (`forbidden`); checked before the body is validated", body = ErrorBody),
        (status = 404, description = "No such title in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The title changed since `version` (`conflict`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `reason`, `settled_on` (after today, or before the title's issue date) or `amount`, or on `reverse_commission` (the title has no live commission of a sale); `not_charged_origin_excluded` (an employee's pay, a month's withheld tax or a payroll title); `offset_title_intercompany`; `not_charged_commission_pending` (a purchase's or a fixation's title with a live broker's commission); `settlement_exceeds_installment` (above what is open); `period_closed` (the month of its date is closed)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn preview(
    State(state): NotChargedState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    request: Result<ApiJson<NotChargedBody>, Response>,
) -> Response {
    if let Err(error) = require_owner(&actor) {
        return error.into_response();
    }
    let request = match request {
        Ok(ApiJson(request)) => request,
        Err(rejection) => return rejection,
    };
    let finance = &state.finance;
    match PreviewNotChargedUseCase::new(
        finance.repositories.clone(),
        finance.ports.clone(),
        state.key.clone(),
    )
    .handle(
        &actor,
        NotChargedInput {
            title_id: id,
            amount: request.amount,
            settled_on: request.settled_on,
            reason: request.reason,
            version: request.version,
            reverse_commission: request.reverse_commission,
        },
    )
    .await
    {
        Ok(response) => Json(NotChargedPreviewBody {
            data: response.data.into(),
        })
        .into_response(),
        Err(error) => error.into_response(),
    }
}

#[utoipa::path(
    post,
    path = "/titles/{id}/not-charged",
    operation_id = "finance_title_not_charged_register",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The title's id"),
        ("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per register, sent again with every retry of the same request. For 7 days, the same key and body answer what the first request saved, and save nothing"),
    ),
    request_body = RegisterNotChargedBody,
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again, whatever happened since to the title's version, what it owes or the preview's token: the title as it is now; nothing is saved", body = NotChargedTitleBody),
        (status = 201, description = "One title, one request. One offset (`not_charged` on a receivable, `creditor_forgave` on a payable) and its settlements over the open installments, oldest due date first; no account and no transaction. With `reverse_commission`, in the same commit, the broker's commission is reversed whole, his bill shrinks down to what was paid, and the paid part is proposed as his debit, a receivable due today when the preview said `broker_debit_confirms`. The title as `finance_title_get` answers it", body = NotChargedTitleBody),
        (status = 400, description = "Malformed request or `Idempotency-Key`, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner of the active company, an integration key, or an assistant connection (`forbidden`); checked before the body is validated", body = ErrorBody),
        (status = 404, description = "No such title in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The title changed since `version` or at the same time (`conflict`), or since the preview, or the body differs from it, or the token expired (`preview_stale`); expense categories have both names of the category of the broker's debit (`category_name_in_use`)", body = ErrorBody),
        (status = 422, description = "As the preview; the `Idempotency-Key` already saved a register with another body (`idempotency_key_reused`), or that one was reversed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(state): NotChargedState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    request: Result<IdempotentJson<RegisterNotChargedBody>, Response>,
) -> Response {
    if let Err(error) = require_owner(&actor) {
        return error.into_response();
    }
    let (request, retry) = match request {
        Ok(IdempotentJson(request, retry)) => (request, retry),
        Err(rejection) => return rejection,
    };
    let finance = &state.finance;
    match RegisterNotChargedUseCase::new(
        finance.repositories.clone(),
        finance.ports.clone(),
        state.key.clone(),
    )
    .handle(
        &actor,
        RegisterNotChargedRequest {
            input: NotChargedInput {
                title_id: id,
                amount: request.amount,
                settled_on: request.settled_on,
                reason: request.reason,
                version: request.version,
                reverse_commission: request.reverse_commission,
            },
            preview_token: request.preview_token,
            retry,
        },
    )
    .await
    {
        Ok(response) => (
            if response.replayed {
                StatusCode::OK
            } else {
                StatusCode::CREATED
            },
            Json(NotChargedTitleBody {
                data: TitleDetailData::new(&response.data, &response.labels),
            }),
        )
            .into_response(),
        Err(error) => error.into_response(),
    }
}

#[utoipa::path(
    post,
    path = "/offsets/{id}/reverse",
    operation_id = "finance_offset_reverse",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The offset's id")),
    request_body = ReverseOffsetBody,
    responses(
        (status = 200, description = "A \"Não cobrar\" (`not_charged` or `creditor_forgave`), an encontro (`encontro`, with `title_id`; both titles open again) or a part of a contract's advance deducted from a bill (`contract_advance`, back on the advance) reversed whole: its rows are kept, marked reversed with who and why, and the installments open again; a broker's bill of undone loads falls with it, or is removed. The title as `finance_title_get` answers it", body = NotChargedTitleBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not an owner of the active company, an integration key, or an assistant connection (`forbidden`); checked before the body is validated. For a `contract_advance`, missing `settlement:delete`, `contract:read` or `title:read`, or not a person on screen", body = ErrorBody),
        (status = 404, description = "No such \"Não cobrar\", encontro or deduction in the company, or it was already reversed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The title changed since `version` or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `reason` (10 to 200 characters, no control or invisible character) or on `title_id` (missing for an encontro, or not one of the offset's titles); `offset_is_intercompany` (an `intercompany_not_charged` offset: reverse it through the pair between the companies); settled before the installment was marked to be paid back to a person (`installment_marked_for_reimbursement`); `period_closed` (the month of its date is closed)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reverse(
    State(state): NotChargedState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    request: Result<ApiJson<ReverseOffsetBody>, Response>,
) -> Response {
    if let Err(error) = may_reverse(&actor) {
        return error.into_response();
    }
    let request = match request {
        Ok(ApiJson(request)) => request,
        Err(rejection) => {
            return match require_owner(&actor) {
                Ok(_) => rejection,
                Err(error) => error.into_response(),
            };
        }
    };
    let finance = &state.finance;
    match ReverseOffsetUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .for_title(request.title_id)
        .of_load(request.load_sale_id)
        .handle(
            &actor,
            ReverseOffsetRequest {
                id,
                reason: request.reason,
                version: request.version,
            },
        )
        .await
    {
        Ok(response) => Json(NotChargedTitleBody {
            data: TitleDetailData::new(&response.data, &response.labels),
        })
        .into_response(),
        Err(error) => error.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_with_a_channel_an_assistant_connection_or_a_list_is_refused() {
        for extra in [
            r#""channel":"session""#,
            r#""assistant_connection_id":"0f000000-0000-4000-8000-000000000001""#,
            r#""title_ids":["0f000000-0000-4000-8000-000000000001"]"#,
        ] {
            let text = format!(
                r#"{{"amount":1,"settled_on":"2026-12-14","reason":"Combinado com o dono.","version":1,{extra}}}"#
            );
            let refused = serde_json::from_str::<NotChargedBody>(&text).unwrap_err();
            assert!(refused.to_string().contains("unknown field"), "{refused}");
            let text = format!(
                r#"{{"amount":1,"settled_on":"2026-12-14","reason":"Combinado com o dono.","version":1,"preview_token":"x",{extra}}}"#
            );
            let refused = serde_json::from_str::<RegisterNotChargedBody>(&text).unwrap_err();
            assert!(refused.to_string().contains("unknown field"), "{refused}");
        }
        assert!(
            serde_json::from_str::<ReverseOffsetBody>(
                r#"{"reason":"Lançado por engano.","version":1,"channel":"session"}"#
            )
            .is_err()
        );
    }

    #[test]
    fn a_batch_body_is_refused() {
        assert!(
            serde_json::from_str::<NotChargedBody>(
                r#"[{"amount":1,"settled_on":"2026-12-14","reason":"Combinado com o dono.","version":1}]"#
            )
            .is_err()
        );
    }
}
