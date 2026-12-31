use axum::extract::State;
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiQuery, ErrorBody};
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, ValueLeftData};
use crate::application::usecases::contract::list::ContractFilterInput;
use crate::application::usecases::contracts_totals::{
    Basis, ContractsTotalsRequest, ContractsTotalsUseCase, Figure, HarvestTotals, ProductTotals,
    Side, Situation,
};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ContractsTotalsQuery {
    #[param(example = "sale")]
    kind: Option<String>,
    partner_id: Option<Uuid>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(example = "on_fixation")]
    payment_modality: Option<String>,
    #[param(example = "open")]
    status: Option<String>,
    #[param(example = "004/2026")]
    number: Option<String>,
    broker_id: Option<Uuid>,
    #[param(example = "false")]
    signed: Option<String>,
    #[param(example = "false")]
    complete: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TotalsFigureData {
    #[schema(example = 270_000_000)]
    quantity: i64,
    #[schema(required = true, example = 49_080_000)]
    value: Option<i64>,
    #[schema(example = 24_000_000)]
    unpriced_quantity: i64,
}

impl From<Figure> for TotalsFigureData {
    fn from(figure: Figure) -> Self {
        Self {
            quantity: figure.quantity,
            value: figure.value,
            unpriced_quantity: figure.unpriced_quantity,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TotalsSideData {
    contracted: TotalsFigureData,
    to_move: TotalsFigureData,
    by_value: ValueLeftData,
}

impl From<Side> for TotalsSideData {
    fn from(side: Side) -> Self {
        Self {
            contracted: side.contracted.into(),
            to_move: side.to_move.into(),
            by_value: side.by_value.into(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TotalsOpenData {
    #[schema(required = true)]
    sale: Option<TotalsSideData>,
    #[schema(required = true)]
    purchase: Option<TotalsSideData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TotalsClosedData {
    #[schema(required = true)]
    sale: Option<TotalsFigureData>,
    #[schema(required = true)]
    purchase: Option<TotalsFigureData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TotalsBasisData {
    #[schema(example = "sale_over")]
    direction: String,
    #[schema(example = 3_600_000)]
    difference: i64,
}

impl From<Basis> for TotalsBasisData {
    fn from(basis: Basis) -> Self {
        Self {
            direction: basis.direction.as_str().to_string(),
            difference: basis.difference,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TotalsSituationData {
    contracted: TotalsBasisData,
    to_move: TotalsBasisData,
}

impl From<Situation> for TotalsSituationData {
    fn from(situation: Situation) -> Self {
        Self {
            contracted: situation.contracted.into(),
            to_move: situation.to_move.into(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TotalsProductData {
    product_id: Uuid,
    #[schema(example = "Soja")]
    product_name: String,
    open: TotalsOpenData,
    closed: TotalsClosedData,
    #[schema(required = true)]
    situation: Option<TotalsSituationData>,
    has_closed: bool,
    #[schema(required = true, example = "farm")]
    situation_unavailable: Option<String>,
}

impl From<ProductTotals> for TotalsProductData {
    fn from(product: ProductTotals) -> Self {
        Self {
            product_id: product.product_id,
            product_name: product.product_name,
            open: TotalsOpenData {
                sale: product.open.sale.map(Into::into),
                purchase: product.open.purchase.map(Into::into),
            },
            closed: TotalsClosedData {
                sale: product.closed.sale.map(Into::into),
                purchase: product.closed.purchase.map(Into::into),
            },
            situation: product.situation.map(Into::into),
            has_closed: product.has_closed,
            situation_unavailable: product
                .situation_unavailable
                .map(|reason| reason.as_str().to_string()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TotalsGroupData {
    harvest_id: Uuid,
    #[schema(example = "Soja 2025/26")]
    harvest_name: String,
    products: Vec<TotalsProductData>,
}

impl From<HarvestTotals> for TotalsGroupData {
    fn from(group: HarvestTotals) -> Self {
        Self {
            harvest_id: group.harvest_id,
            harvest_name: group.harvest_name,
            products: group.products.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractsTotalsBody {
    company_kind: CompanyKind,
    groups: Vec<TotalsGroupData>,
}

pub fn active_company_kind(
    extension: Option<Extension<CompanyKind>>,
) -> Result<CompanyKind, UseCaseError> {
    extension
        .map(|Extension(kind)| kind)
        .ok_or_else(|| RepositoryError::Unexpected("the active company kind is missing".into()))
        .map_err(UseCaseError::from)
}

#[utoipa::path(
    get,
    path = "/finance/reports/contracts-totals",
    operation_id = "finance_contracts_totals",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(ContractsTotalsQuery),
    responses(
        (status = 200, description = "The totals of **all** the contracts the filters select (not a page), one group per safra (`starts_on` descending, then name) and, inside it, one block per product (by name); sacas and reais of different products are never added. Takes exactly the filters of `GET /contracts` except paging; `status` decides the sections, not the groups: a safra and product appears when any of its contracts passes the other filters, `open` is `null` with `status=closed`, `closed` is `null` with `status=open`, and `has_closed` says whether a closed contract passes every filter but `status`. Each `Figure` is `quantity` and `unpriced_quantity` in grams and `value` in cents of the priced part only, rounded once per group, side and basis (`null` when it does not fit a 64-bit integer); the figure is partial while `unpriced_quantity` is above 0. `open.*.contracted` is the contracted quantity and `open.*.to_move` what is still to deliver (sale) or receive (purchase), the same as `to_deliver`/`to_receive` of the harvest position; a contract delivered above its quantity counts 0 in `to_move`. A contract by value adds nothing to these figures: `open.*.by_value` has how many open ones still lack something (`contracts`) and how much, in cents (`value`). `closed.*` carries the contracted figure only. `situation` compares the open sale and purchase in grams (`direction` and a non-negative `difference`), never in reais; it is `null` with `situation_unavailable` `farm`, `closed_only` (`status=closed`) or `kind_filter` (`kind` set). A farm sees only sale (`purchase` is `null` everywhere). Removed contracts never count. Nothing is written", body = ContractsTotalsBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A `harvest_id`, `product_id`, `partner_id` or `broker_id` that is not the company's (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid kind, modality, status, signed or complete (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn totals(
    State(finance): FinanceState,
    actor: Actor,
    company_kind: Option<Extension<CompanyKind>>,
    ApiQuery(query): ApiQuery<ContractsTotalsQuery>,
) -> Result<Json<ContractsTotalsBody>, UseCaseError> {
    let company_kind = active_company_kind(company_kind)?;
    let response = ContractsTotalsUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ContractsTotalsRequest {
                company_kind,
                filter: ContractFilterInput {
                    kind: query.kind,
                    partner_id: query.partner_id,
                    product_id: query.product_id,
                    harvest_id: query.harvest_id,
                    payment_modality: query.payment_modality,
                    status: query.status,
                    number: query.number,
                    broker_id: query.broker_id,
                    signed: query.signed,
                    complete: query.complete,
                },
            },
        )
        .await?;
    Ok(Json(ContractsTotalsBody {
        company_kind: response.company_kind,
        groups: response.groups.into_iter().map(Into::into).collect(),
    }))
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;

    use super::*;

    #[test]
    fn a_request_without_the_company_kind_is_an_internal_error_not_a_grain_merchant() {
        let error = active_company_kind(None).unwrap_err();

        assert_eq!(
            error.into_response().status(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }

    #[test]
    fn the_kind_the_middleware_inserted_is_used() {
        assert_eq!(
            active_company_kind(Some(Extension(CompanyKind::Farm))).unwrap(),
            CompanyKind::Farm
        );
    }
}
