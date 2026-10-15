use axum::Json;
use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, TitleSummaryData};
use crate::application::usecases::Labels;
use crate::application::usecases::withdrawal::cancel::{
    CancelWithdrawalRequest, CancelWithdrawalUseCase,
};
use crate::application::usecases::withdrawal::get::{GetWithdrawalRequest, GetWithdrawalUseCase};
use crate::application::usecases::withdrawal::list::{
    ListWithdrawalsRequest, ListWithdrawalsUseCase,
};
use crate::application::usecases::withdrawal::update::{
    UpdateWithdrawalRequest, UpdateWithdrawalUseCase,
};
use crate::enterprise::entities::withdrawal::Withdrawal;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateWithdrawalBody {
    #[schema(example = 350)]
    fee_per_sack: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithdrawalChargeData {
    fee_per_sack: i64,
    value: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithdrawalData {
    id: Uuid,
    movement_id: Uuid,
    #[schema(required = true)]
    ticket_id: Option<Uuid>,
    #[schema(required = true, example = "000123")]
    ticket_scale_code: Option<String>,
    producer_id: Uuid,
    #[schema(required = true, example = "João da Silva")]
    producer_name: Option<String>,
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    quantity: i64,
    withdrawn_on: NaiveDate,
    #[schema(example = "priced")]
    status: String,
    #[schema(required = true)]
    charge: Option<WithdrawalChargeData>,
    #[serde(flatten)]
    title: TitleSummaryData,
    created_at: DateTime<Utc>,
}

impl WithdrawalData {
    fn new(withdrawal: &Withdrawal, labels: &Labels) -> Self {
        Self {
            id: withdrawal.id(),
            movement_id: withdrawal.movement_id(),
            ticket_id: withdrawal.ticket_id(),
            ticket_scale_code: withdrawal
                .ticket_id()
                .and_then(|id| labels.ticket(id))
                .map(str::to_string),
            producer_id: withdrawal.producer_id(),
            producer_name: labels.partner(withdrawal.producer_id()).map(str::to_string),
            product_id: withdrawal.product_id(),
            product_name: labels
                .product(withdrawal.product_id())
                .map(|product| product.name.clone()),
            harvest_id: withdrawal.harvest_id(),
            harvest_name: withdrawal
                .harvest_id()
                .and_then(|id| labels.harvest(id))
                .map(str::to_string),
            quantity: withdrawal.quantity(),
            withdrawn_on: withdrawal.withdrawn_on(),
            status: withdrawal.status().as_str().to_string(),
            charge: withdrawal.charge().map(|charge| WithdrawalChargeData {
                fee_per_sack: charge.fee_per_sack(),
                value: charge.value(),
            }),
            title: TitleSummaryData::from_labels(labels, withdrawal.id()),
            created_at: withdrawal.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithdrawalBody {
    data: WithdrawalData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithdrawalListBody {
    data: Vec<WithdrawalData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct WithdrawalListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    producer_id: Option<Uuid>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(example = "pending")]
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
    path = "/withdrawals",
    operation_id = "finance_withdrawal_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(WithdrawalListQuery),
    responses(
        (status = 200, description = "The company's withdrawals (a producer taking his own grain out), latest first (`withdrawn_on`, `created_at`, then `id`); `from` and `to` are dates on `withdrawn_on`", body = WithdrawalListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withdrawal:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, status, or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<WithdrawalListQuery>,
) -> Result<Json<WithdrawalListBody>, UseCaseError> {
    let response = ListWithdrawalsUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListWithdrawalsRequest {
                page: query.page,
                per_page: query.per_page,
                producer_id: query.producer_id,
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
    Ok(Json(WithdrawalListBody {
        data: response
            .data
            .iter()
            .map(|withdrawal| WithdrawalData::new(withdrawal, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/withdrawals/{id}",
    operation_id = "finance_withdrawal_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The withdrawal's id")),
    responses(
        (status = 200, description = "The withdrawal, with its fee and its receivable", body = WithdrawalBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withdrawal:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such withdrawal in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<WithdrawalBody>, UseCaseError> {
    let response = GetWithdrawalUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetWithdrawalRequest { id })
        .await?;
    Ok(Json(WithdrawalBody {
        data: WithdrawalData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    patch,
    path = "/withdrawals/{id}",
    operation_id = "finance_withdrawal_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The withdrawal's id")),
    request_body(
        content = UpdateWithdrawalBody,
        description = "The drying and cleaning fee per saca; the withdrawal is valued and its receivable created, updated, or removed (at 0), only while it has no settlement"
    ),
    responses(
        (status = 200, description = "The withdrawal", body = WithdrawalBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withdrawal:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such withdrawal in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It, or its receivable, changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Its receivable has settlements (`title_has_settlements`), it was canceled or undone (`withdrawal_undone`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateWithdrawalBody>,
) -> Result<Json<WithdrawalBody>, UseCaseError> {
    let response =
        UpdateWithdrawalUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                UpdateWithdrawalRequest {
                    id,
                    fee_per_sack: body.fee_per_sack,
                },
            )
            .await?;
    Ok(Json(WithdrawalBody {
        data: WithdrawalData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    post,
    path = "/withdrawals/{id}/cancel",
    operation_id = "finance_withdrawal_cancel",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The withdrawal's id")),
    responses(
        (status = 200, description = "The withdrawal, canceled, with its receivable removed; the names are null", body = WithdrawalBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withdrawal:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such withdrawal in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Its receivable has settlements (`title_has_settlements`), or it was already canceled or undone (`withdrawal_undone`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn cancel(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<WithdrawalBody>, UseCaseError> {
    let response = CancelWithdrawalUseCase::new(finance.repositories.clone())
        .handle(&actor, CancelWithdrawalRequest { id })
        .await?;
    Ok(Json(WithdrawalBody {
        data: WithdrawalData::new(&response.data, &Labels::default()),
    }))
}
