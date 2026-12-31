use axum::Json;
use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::usecases::Labels;
use crate::application::usecases::company_withdrawal::list::{
    ListCompanyWithdrawalsRequest, ListCompanyWithdrawalsUseCase,
};
use crate::application::usecases::company_withdrawal::update::{
    UpdateCompanyWithdrawalRequest, UpdateCompanyWithdrawalUseCase,
};
use crate::application::usecases::company_withdrawal::{CompanyWithdrawalView, TypedAnswer};

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateCompanyWithdrawalBody {
    /// The version read; another one answers 409
    #[schema(example = 0)]
    version: i64,
    /// `own_use`, `donation`, `sample` or `other`
    #[schema(example = "donation")]
    purpose: Option<String>,
    /// Up to 200 characters
    #[schema(example = "Festa da comunidade")]
    reason: Option<String>,
    /// Who received it, a partner of the company
    recipient_id: Option<Uuid>,
}

/// The company's grain that left without a buyer: no sale and no bill
#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyWithdrawalData {
    id: Uuid,
    movement_id: Uuid,
    #[schema(required = true)]
    ticket_id: Option<Uuid>,
    #[schema(required = true, example = "000123")]
    ticket_scale_code: Option<String>,
    product_id: Uuid,
    #[schema(required = true, example = "Milho")]
    product_name: Option<String>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Milho 2026")]
    harvest_name: Option<String>,
    /// Grams
    #[schema(example = 2_400_000)]
    quantity: i64,
    withdrawn_on: NaiveDate,
    /// `waiting` (no reason yet), `answered`, `sold` (it became a sale) or `undone`
    #[schema(example = "answered")]
    status: String,
    /// `own_use`, `donation`, `sample` or `other`; `null` without an answer
    #[schema(required = true, example = "donation")]
    purpose: Option<String>,
    /// `null` without an answer. The reason, the recipient and who answered are always `null` for
    /// an integration key and the assistant
    #[schema(required = true, example = "Festa da comunidade")]
    reason: Option<String>,
    #[schema(required = true)]
    recipient_id: Option<Uuid>,
    #[schema(required = true, example = "João da Silva")]
    recipient_name: Option<String>,
    /// `null` also when an integration key answered
    #[schema(required = true, example = "Maria")]
    answered_by_name: Option<String>,
    #[schema(required = true)]
    answered_at: Option<DateTime<Utc>>,
    /// Whether "Foi venda" may be answered; `false` for the grain of a canceled sale
    can_become_sale: bool,
    /// Cents: the quantity at the average the company paid for this product and harvest. `null`
    /// with no purchase priced, or without `finance_report:read`
    #[schema(required = true, example = 472_000)]
    cost: Option<i64>,
    #[schema(example = 1)]
    version: i64,
}

impl CompanyWithdrawalData {
    fn new(view: &CompanyWithdrawalView, labels: &Labels) -> Self {
        let withdrawal = &view.withdrawal;
        let answer = withdrawal.answer.as_ref();
        let shown = answer.filter(|_| view.shows_answer);
        let recipient_id = shown.and_then(|answer| answer.recipient_id);
        Self {
            id: withdrawal.id,
            movement_id: withdrawal.movement_id,
            ticket_id: withdrawal.ticket_id,
            ticket_scale_code: withdrawal
                .ticket_id
                .and_then(|id| labels.ticket(id))
                .map(str::to_string),
            product_id: withdrawal.product_id,
            product_name: labels
                .product(withdrawal.product_id)
                .map(|product| product.name.clone()),
            harvest_id: withdrawal.harvest_id,
            harvest_name: withdrawal
                .harvest_id
                .and_then(|id| labels.harvest(id))
                .map(str::to_string),
            quantity: withdrawal.quantity,
            withdrawn_on: withdrawal.withdrawn_on,
            status: withdrawal.status.to_string(),
            purpose: answer.map(|answer| answer.purpose.to_string()),
            reason: shown.map(|answer| answer.reason.clone()),
            recipient_id,
            recipient_name: recipient_id
                .and_then(|id| labels.partner(id))
                .map(str::to_string),
            answered_by_name: shown
                .and_then(|answer| answer.answered_by)
                .and_then(|id| labels.member(id))
                .map(str::to_string),
            answered_at: answer.map(|answer| answer.answered_at),
            can_become_sale: false,
            cost: view.cost,
            version: withdrawal.version,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyWithdrawalBody {
    data: CompanyWithdrawalData,
}

/// Of the whole filter; without `status`, the `sold` and the `undone` ones are left out
#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyWithdrawalTotals {
    /// Grams
    quantity: i64,
    /// The sum of the lines' `cost`; `null` when no line has one
    #[schema(required = true)]
    cost: Option<i64>,
    /// Grams of the lines without `cost`
    quantity_without_cost: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyWithdrawalListMeta {
    page: u32,
    per_page: u32,
    total: i64,
    totals: CompanyWithdrawalTotals,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompanyWithdrawalListBody {
    data: Vec<CompanyWithdrawalData>,
    meta: CompanyWithdrawalListMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CompanyWithdrawalListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(example = "waiting")]
    status: Option<String>,
    #[param(example = "2026-03-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    to: Option<NaiveDate>,
    ticket_id: Option<Uuid>,
    movement_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    path = "/company-withdrawals",
    operation_id = "finance_company_withdrawal_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(CompanyWithdrawalListQuery),
    responses(
        (status = 200, description = "The company's own grain that left without a buyer, latest first (`withdrawn_on`, `created_at`, then `id`); `from` and `to` are dates on `withdrawn_on`; `meta.totals` sums the whole filter", body = CompanyWithdrawalListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sale:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, status, or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<CompanyWithdrawalListQuery>,
) -> Result<Json<CompanyWithdrawalListBody>, UseCaseError> {
    let response =
        ListCompanyWithdrawalsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListCompanyWithdrawalsRequest {
                    page: query.page,
                    per_page: query.per_page,
                    product_id: query.product_id,
                    harvest_id: query.harvest_id,
                    status: query.status,
                    from: query.from,
                    to: query.to,
                    ticket_id: query.ticket_id,
                    movement_id: query.movement_id,
                },
            )
            .await?;
    Ok(Json(CompanyWithdrawalListBody {
        data: response
            .data
            .iter()
            .map(|view| CompanyWithdrawalData::new(view, &response.labels))
            .collect(),
        meta: CompanyWithdrawalListMeta {
            page: response.meta.page,
            per_page: response.meta.per_page,
            total: response.meta.total,
            totals: CompanyWithdrawalTotals {
                quantity: response.totals.quantity,
                cost: response.totals.cost,
                quantity_without_cost: response.totals.quantity_without_cost,
            },
        },
    }))
}

#[utoipa::path(
    patch,
    path = "/company-withdrawals/{id}",
    operation_id = "finance_company_withdrawal_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The company withdrawal's id")),
    request_body(
        content = UpdateCompanyWithdrawalBody,
        description = "Why the grain left: the first answer or its correction, also in a closed month or harvest"
    ),
    responses(
        (status = 200, description = "The withdrawal, answered", body = CompanyWithdrawalBody),
        (status = 400, description = "Malformed request, a missing `version` or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `sale:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such withdrawal or recipient in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Someone else answered it first (`conflict`)", body = ErrorBody),
        (status = 422, description = "No `purpose` or an unknown one, no `reason` or one too long (`invalid`, with `field`), or it became a sale or was undone (`company_withdrawal_ended`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateCompanyWithdrawalBody>,
) -> Result<Json<CompanyWithdrawalBody>, UseCaseError> {
    let response =
        UpdateCompanyWithdrawalUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                UpdateCompanyWithdrawalRequest {
                    id,
                    version: body.version,
                    answer: TypedAnswer {
                        purpose: body.purpose,
                        reason: body.reason,
                        recipient_id: body.recipient_id,
                    },
                },
            )
            .await?;
    Ok(Json(CompanyWithdrawalBody {
        data: CompanyWithdrawalData::new(&response.data, &response.labels),
    }))
}
