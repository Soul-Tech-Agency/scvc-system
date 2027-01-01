use std::sync::Arc;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use utoipa::{IntoParams, ToSchema};

use crate::application::repositories::traits::cash_forecast_reader::ForecastAmounts;
use crate::application::usecases::cash_forecast::{
    CashForecast, CashForecastRequest, CashForecastUseCase, ForecastLine, VisiblePending,
};
use crate::infra::database::cash_forecast_reader::PgCashForecastReader;

/// `router` merges it: the forecast reads the database by itself and needs no port.
pub fn cash_forecast_router(pool: PgPool) -> Router {
    Router::new()
        .route("/finance/cash-forecast", get(forecast))
        .with_state(pool)
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CashForecastQuery {
    #[param(example = "2026-10-15")]
    from: NaiveDate,
    #[param(example = "2026-11-14")]
    to: NaiveDate,
    #[param(example = "week")]
    group: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ForecastAmountsData {
    #[schema(example = 1_200_000)]
    receivable: i64,
    #[schema(example = 800_000)]
    payable: i64,
}

impl From<ForecastAmounts> for ForecastAmountsData {
    fn from(amounts: ForecastAmounts) -> Self {
        Self {
            receivable: amounts.receivable,
            payable: amounts.payable,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ForecastLineData {
    from: NaiveDate,
    to: NaiveDate,
    #[schema(example = 1_200_000)]
    receivable: i64,
    #[schema(example = 800_000)]
    payable: i64,
    /// Expected at the end of the line, without the overdue
    #[schema(example = 7_400_000)]
    balance: i64,
}

impl From<ForecastLine> for ForecastLineData {
    fn from(line: ForecastLine) -> Self {
        Self {
            from: line.from,
            to: line.to,
            receivable: line.amounts.receivable,
            payable: line.amounts.payable,
            balance: line.balance,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ForecastPendingData {
    #[schema(required = true, example = 2)]
    purchases: Option<i64>,
    #[schema(required = true, example = 1)]
    sales: Option<i64>,
    #[schema(required = true, example = 3)]
    contracts_to_deliver: Option<i64>,
    #[schema(required = true, example = 0)]
    contracts_to_receive: Option<i64>,
    /// Customers' credits with a balance: no one knows when each will be used or returned
    #[schema(example = 0)]
    customer_credits: i64,
}

impl From<VisiblePending> for ForecastPendingData {
    fn from(pending: VisiblePending) -> Self {
        Self {
            purchases: pending.purchases,
            sales: pending.sales,
            contracts_to_deliver: pending.contracts_to_deliver,
            contracts_to_receive: pending.contracts_to_receive,
            customer_credits: pending.customer_credits,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CashForecastData {
    today: NaiveDate,
    #[schema(example = 7_000_000)]
    balance: i64,
    before: ForecastAmountsData,
    lines: Vec<ForecastLineData>,
    lowest_on: NaiveDate,
    #[schema(example = 6_100_000)]
    lowest_balance: i64,
    overdue: ForecastAmountsData,
    undone: ForecastAmountsData,
    /// What the contracts' advances already took off what is to pay and to receive; absent at zero, or
    /// without `contract:read`
    #[serde(skip_serializing_if = "Option::is_none")]
    advances: Option<ForecastAmountsData>,
    payroll_hidden: bool,
    pending: ForecastPendingData,
}

impl From<CashForecast> for CashForecastData {
    fn from(forecast: CashForecast) -> Self {
        Self {
            today: forecast.today,
            balance: forecast.balance,
            before: forecast.before.into(),
            lines: forecast.lines.into_iter().map(Into::into).collect(),
            lowest_on: forecast.lowest_on,
            lowest_balance: forecast.lowest_balance,
            overdue: forecast.overdue.into(),
            undone: forecast.undone.into(),
            advances: (forecast.advances != ForecastAmounts::default())
                .then(|| forecast.advances.into()),
            payroll_hidden: forecast.payroll_hidden,
            pending: forecast.pending.into(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CashForecastBody {
    data: CashForecastData,
}

#[utoipa::path(
    get,
    path = "/finance/cash-forecast",
    operation_id = "finance_cash_forecast",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(CashForecastQuery),
    responses(
        (status = 200, description = "What is expected to come into and go out of the company's cash, computed now (FIN-S4): a forecast, never stored, which changes no balance. `balance` is today's sum of the accounts not removed, without the credit cards. `lines` has each day, week (Monday to Sunday) or month with something due between `from` and `to`, cut to them: the open part of the installments of titles not removed (`receivable`, `payable`; the credit cards' bills by their due date are in `payable`), and `balance`, what is expected at the end of the line without the overdue. `before` is what falls due from today until the day before `from`, already in every `balance`. `lowest_balance` is the lowest end of day from today to `to` (today's balance included), on `lowest_on`, whatever the `group`. Apart, and in no balance: `overdue`, due before today in Brasília; and `undone`, the open part of titles whose operation was canceled or reversed, of any date. What was settled, reversed or not charged is never open. For who has `contract:read`, the balance of a contract's advances is taken off that contract's open bills, the first due first and never below zero, in every figure but `undone`; `advances` says how much was taken off what falls due until `to`, the overdue included. `payroll_hidden` is true when payroll amounts due until `to` were left out of every figure, for who has no `payroll:read`. `pending` counts, never values, what has no price or date yet: purchases and sales without a price, and open contracts still to deliver (sale) and to receive (purchase), except those whose missing part was accepted by `Tolerar diferença`; each is `null` without `purchase:read`, `sale:read` or `contract:read`; and `customer_credits`, the customers' credits not used nor returned whole. Money in cents", body = CashForecastBody),
        (status = 400, description = "Malformed query or a missing parameter (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `title:read` or `account:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "`from` before today in Brasília, `to` before `from` or more than a year ahead, or a `group` that isn't `day`, `week` or `month` (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn forecast(
    State(pool): State<PgPool>,
    actor: Actor,
    ApiQuery(query): ApiQuery<CashForecastQuery>,
) -> Result<Json<CashForecastBody>, UseCaseError> {
    let response = CashForecastUseCase::new(Arc::new(PgCashForecastReader::new(pool)))
        .handle(
            &actor,
            CashForecastRequest {
                from: query.from,
                to: query.to,
                group: query.group.parse()?,
            },
        )
        .await?;
    Ok(Json(CashForecastBody {
        data: response.data.into(),
    }))
}
