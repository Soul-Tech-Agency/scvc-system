use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::card::CardBillData;
use super::common::FinanceState;
use super::title::{TitleData, TitleListMeta};
use crate::application::repositories::traits::credit_card_repository::Payable;
use crate::application::usecases::title::list::ListTitlesRequest;
use crate::application::usecases::title::payables::ListPayablesUseCase;
use crate::enterprise::value_objects::title_kind::TitleKind;

/// Exactly one of `title` and `bill` is not `null`, as `type` says
#[derive(Debug, Serialize, ToSchema)]
pub struct PayableData {
    /// `title` or `card_bill`
    #[serde(rename = "type")]
    #[schema(example = "card_bill")]
    kind: &'static str,
    #[schema(required = true)]
    title: Option<TitleData>,
    #[schema(required = true)]
    bill: Option<CardBillData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PayableListBody {
    data: Vec<PayableData>,
    meta: TitleListMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PayableListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    partner_id: Option<Uuid>,
    category_id: Option<Uuid>,
    #[param(example = "open")]
    status: Option<String>,
    #[param(example = "2026-03-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    to: Option<NaiveDate>,
    #[param(example = "purchase")]
    origin: Option<String>,
    origin_id: Option<Uuid>,
    planting_id: Option<Uuid>,
    machine_id: Option<Uuid>,
    /// `with`: every active payment has a receipt; `without`: some has none (a title without payments: neither)
    #[param(example = "without")]
    receipt: Option<String>,
    /// `with` or `without` a nota fiscal (attached, issued for the sale, or imported)
    #[param(example = "without")]
    invoice: Option<String>,
    /// `true`: a receipt's amount differs from its active payments
    mismatch: Option<bool>,
    /// `false` leaves payroll accounts out
    payroll: Option<bool>,
    /// Searches the description, case-insensitively
    #[param(example = "energia")]
    q: Option<String>,
    /// `true`: only the titles with a live "Não cobrado" or "Perdoado pelo credor" (#140)
    not_charged: Option<bool>,
}

#[utoipa::path(
    get,
    path = "/payables",
    operation_id = "finance_payable_list",
    tag = "finance",
    description = "Contas a pagar: what the company owes, the payable titles and the credit cards' bills together. A bill is no expense: the purchases in it already are.",
    security(("session" = []), ("integration_key" = [])),
    params(PayableListQuery),
    responses(
        (status = 200, description = "The payable titles not removed and the bills that hold something, by the next open due date (settled ones last), then latest first. The filters are the ones of `GET /titles`; a filter by partner, category, origin, plantio, machine, document, payroll or \"Não cobrar\" leaves the bills out, and `q` searches a bill by its card's name. `meta.totals` sums what is open in the whole filtered set, and the overdue part of it", body = PayableListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, status, origin, or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PayableListQuery>,
) -> Result<Json<PayableListBody>, UseCaseError> {
    let response = ListPayablesUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListTitlesRequest {
                page: query.page,
                per_page: query.per_page,
                kind: Some(TitleKind::Payable.as_str().to_string()),
                partner_id: query.partner_id,
                category_id: query.category_id,
                status: query.status,
                from: query.from,
                to: query.to,
                origin: query.origin,
                origin_id: query.origin_id,
                planting_id: query.planting_id,
                machine_id: query.machine_id,
                receipt: query.receipt,
                invoice: query.invoice,
                mismatch: query.mismatch,
                payroll: query.payroll,
                q: query.q,
                not_charged: query.not_charged,
            },
        )
        .await?;
    Ok(Json(PayableListBody {
        data: response
            .data
            .iter()
            .map(|item| match item {
                Payable::Title(title) => PayableData {
                    kind: "title",
                    title: Some(
                        TitleData::new(title, &response.labels)
                            .with_documents(response.documents.get(&title.id())),
                    ),
                    bill: None,
                },
                Payable::Bill(bill) => PayableData {
                    kind: "card_bill",
                    title: None,
                    bill: Some(CardBillData::new(&bill.figures, &bill.card_name)),
                },
            })
            .collect(),
        meta: TitleListMeta::new(&response.meta, response.totals),
    }))
}
