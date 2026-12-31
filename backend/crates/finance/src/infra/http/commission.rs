use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, RateData, offset_only};
use crate::application::repositories::traits::commission_repository::CommissionTotals;
use crate::application::usecases::Labels;
use crate::application::usecases::commission::CommissionView;
use crate::application::usecases::commission::get::{GetCommissionRequest, GetCommissionUseCase};
use crate::application::usecases::commission::list::{
    ListCommissionsRequest, ListCommissionsUseCase,
};
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;

#[derive(Debug, Serialize, ToSchema)]
pub struct CommissionData {
    id: Uuid,
    brokerage_id: Uuid,
    contract_id: Uuid,
    #[schema(required = true, example = "004/2026")]
    contract_number: Option<String>,
    #[schema(required = true, example = "sale")]
    contract_kind: Option<String>,
    /// The partner `contract_partner_name` names.
    contract_partner_id: Option<Uuid>,
    #[schema(required = true, example = "Cerealista Boa Safra")]
    contract_partner_name: Option<String>,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    broker_id: Uuid,
    #[schema(required = true, example = "Valdemar")]
    broker_name: Option<String>,
    #[schema(example = "sale")]
    origin: String,
    #[schema(required = true)]
    origin_id: Option<Uuid>,
    #[schema(required = true)]
    origin_sale_id: Option<Uuid>,
    earned_on: NaiveDate,
    rate: RateData,
    #[schema(required = true, example = 5_000)]
    value: Option<i64>,
    /// What is still to pay of it; `null` when it counts in no payable
    #[schema(required = true, example = 5_000)]
    open_amount: Option<i64>,
    #[schema(example = "earned")]
    status: String,
    #[schema(required = true, example = "2026-06-30")]
    due_on: Option<NaiveDate>,
    #[schema(required = true)]
    title_id: Option<Uuid>,
    #[schema(required = true, example = "open")]
    title_status: Option<String>,
    /// The payable is closed with no money, only by an encontro de contas
    #[schema(required = false)]
    title_offset_only: bool,
    /// What an encontro de contas settled of the payable, not of this commission alone
    #[schema(required = false)]
    title_encontro_amount: i64,
}

impl CommissionData {
    fn new(view: &CommissionView, labels: &Labels) -> Self {
        let commission = &view.commission;
        let brokerage = &view.brokerage;
        let contract = labels.contract(brokerage.contract_id());
        let title = brokerage
            .due_on()
            .and_then(|_| labels.title_of(brokerage.id()));
        Self {
            id: commission.id(),
            brokerage_id: brokerage.id(),
            contract_id: brokerage.contract_id(),
            contract_number: contract
                .and_then(|contract| contract.number())
                .map(|number| number.as_str().to_string()),
            contract_kind: contract.map(|contract| contract.kind().as_str().to_string()),
            contract_partner_id: contract
                .map(|contract| contract.partner_id())
                .filter(|partner| labels.partner(*partner).is_some()),
            contract_partner_name: contract
                .and_then(|contract| labels.partner(contract.partner_id()))
                .map(str::to_string),
            product_name: contract
                .and_then(|contract| labels.product(contract.product_id()))
                .map(|product| product.name.clone()),
            harvest_name: contract
                .and_then(|contract| labels.harvest(contract.harvest_id()))
                .map(str::to_string),
            broker_id: brokerage.broker_id(),
            broker_name: labels.partner(brokerage.broker_id()).map(str::to_string),
            origin: commission.origin().kind().as_str().to_string(),
            origin_id: commission.origin().id(),
            origin_sale_id: match commission.origin() {
                CommissionOrigin::SaleAllocation(id) => labels.sale_of_allocation(id),
                _ => None,
            },
            earned_on: commission.earned_on(),
            rate: RateData::of(commission.rate()),
            value: commission.value(),
            open_amount: view.open,
            status: commission.status().as_str().to_string(),
            due_on: brokerage.due_on(),
            title_id: title.map(|title| title.id()),
            title_encontro_amount: title.map_or(0, |title| labels.encontro_share(title.id(), None)),
            title_offset_only: title.is_some_and(|title| {
                offset_only(
                    title,
                    labels.not_charged_share(title.id(), None),
                    labels.reversed_share(title.id(), None),
                    labels.encontro_share(title.id(), None),
                )
            }),
            title_status: title.map(|title| {
                crate::enterprise::entities::title::title_status(
                    title,
                    labels.not_charged_share(title.id(), None),
                    labels.reversed_share(title.id(), None),
                )
                .to_string()
            }),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CommissionBody {
    data: CommissionData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CommissionTotalsData {
    #[schema(example = 9_575)]
    earned: i64,
    #[schema(example = 0)]
    without_due_date: i64,
    #[schema(example = 4_575)]
    open: i64,
    #[schema(example = 5_000)]
    settled: i64,
    /// The part of `settled` settled by an encontro de contas
    #[schema(required = false)]
    settled_by_encontro: i64,
}

impl From<CommissionTotals> for CommissionTotalsData {
    fn from(totals: CommissionTotals) -> Self {
        Self {
            earned: totals.earned,
            without_due_date: totals.without_due_date,
            open: totals.open,
            settled: totals.settled,
            settled_by_encontro: totals.settled_by_encontro,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CommissionListMeta {
    page: u32,
    per_page: u32,
    total: i64,
    totals: CommissionTotalsData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CommissionListBody {
    data: Vec<CommissionData>,
    meta: CommissionListMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CommissionListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    broker_id: Option<Uuid>,
    contract_id: Option<Uuid>,
    brokerage_id: Option<Uuid>,
    #[param(example = "earned")]
    status: Option<String>,
    #[param(example = "2026-03-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    to: Option<NaiveDate>,
}

#[utoipa::path(
    get,
    path = "/commissions",
    operation_id = "finance_commission_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(CommissionListQuery),
    responses(
        (status = 200, description = "The brokers' commissions, latest `earned_on` first, then `created_at` and `id`; `from` and `to` are dates on `earned_on`; `status` is `pending` (a percentage waiting for its delivery's price), `earned`, `canceled`, `reverted` (its delivery was undone after the broker's payable was paid, kept for the user to settle by hand), or `reversed` (\"Estornada\": taken back by a reversal, counted in no total). Each one carries its contract, its broker, its delivery (`origin` and `origin_id`: `purchase` or `sale` with its id, `sale_allocation` with the id of the sale's allocation to the contract, `null` for the `fixed` amount; `origin_sale_id` the sale of a `sale_allocation` commission, `null` otherwise), and its brokerage's `due_on` and payable (`title_id`, `title_status`), all three `null` while the brokerage has no date (\"a pagar, sem data\"). `meta.totals` sums the whole filtered set: `earned` (earned and reverted commissions), `without_due_date` (those of brokerages without a date), `open` and `settled` (those of brokerages with a date, the payable's payments counted against the oldest commissions first)", body = CommissionListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `commission:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, status, or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<CommissionListQuery>,
) -> Result<Json<CommissionListBody>, UseCaseError> {
    let response = ListCommissionsUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListCommissionsRequest {
                page: query.page,
                per_page: query.per_page,
                broker_id: query.broker_id,
                contract_id: query.contract_id,
                brokerage_id: query.brokerage_id,
                status: query.status,
                from: query.from,
                to: query.to,
            },
        )
        .await?;
    Ok(Json(CommissionListBody {
        data: response
            .data
            .iter()
            .map(|view| CommissionData::new(view, &response.labels))
            .collect(),
        meta: CommissionListMeta {
            page: response.meta.page,
            per_page: response.meta.per_page,
            total: response.meta.total,
            totals: response.totals.into(),
        },
    }))
}

#[utoipa::path(
    get,
    path = "/commissions/{id}",
    operation_id = "finance_commission_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The commission's id")),
    responses(
        (status = 200, description = "The commission, as `finance_commission_list` answers it. Commissions are never created, changed, or removed through the API: they follow the deliveries and the contract's brokerage", body = CommissionBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `commission:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such commission in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<CommissionBody>, UseCaseError> {
    let response = GetCommissionUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetCommissionRequest { id })
        .await?;
    Ok(Json(CommissionBody {
        data: CommissionData::new(&response.data, &response.labels),
    }))
}
