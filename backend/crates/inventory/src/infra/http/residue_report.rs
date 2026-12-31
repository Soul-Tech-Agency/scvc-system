use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::residue_setting::ResidueSettingUseCases;
use crate::application::repositories::traits::residue_setting_repository::ResidueFigures;
use crate::application::usecases::residue_setting::report::ResidueReportRequest;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ResidueReportQuery {
    #[param(example = "2026-12-01")]
    from: NaiveDate,
    #[param(example = "2026-12-31")]
    to: NaiveDate,
}

/// In grams: `closing` is `opening + produced + bought - sold - donated - without_buyer - used + corrections + other`
#[derive(Debug, Serialize, ToSchema)]
pub struct ResidueReportProductData {
    product_id: Uuid,
    #[schema(example = "Quirera")]
    product_name: String,
    /// The product was removed
    removed: bool,
    /// The balance before the first day; it may be below zero
    #[schema(example = 7_200_000)]
    opening: i64,
    /// What came out of the cleaning of loads
    #[schema(example = 900_000)]
    produced: i64,
    /// Bought, or entered by hand
    #[schema(example = 0)]
    bought: i64,
    /// Left to a buyer, or charged from a partner who owed it
    #[schema(example = 3_000_000)]
    sold: i64,
    /// A partner's debt let go ("Doação")
    #[schema(example = 0)]
    donated: i64,
    /// Left on the scale with no buyer: the load named none, or one whose code was not linked
    #[schema(example = 0)]
    without_buyer: i64,
    /// Left by hand without a buyer, or lost
    #[schema(example = 120_000)]
    used: i64,
    /// Adjustments and corrections, with their sign
    #[schema(example = 0)]
    corrections: i64,
    /// What fits in none of the others, with its sign
    #[schema(example = 0)]
    other: i64,
    /// The balance at the end of the last day
    #[schema(example = 4_980_000)]
    closing: i64,
}

impl From<ResidueFigures> for ResidueReportProductData {
    fn from(figures: ResidueFigures) -> Self {
        Self {
            product_id: figures.product_id,
            closing: figures.closing(),
            product_name: figures.product_name,
            removed: figures.removed,
            opening: figures.opening,
            produced: figures.produced,
            bought: figures.bought,
            sold: figures.sold,
            donated: figures.donated,
            without_buyer: figures.without_buyer,
            used: figures.used,
            corrections: figures.corrections,
            other: figures.other,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ResidueReportData {
    /// Whether the cleaning of a load ever entered the stock, in any period
    ever_produced: bool,
    products: Vec<ResidueReportProductData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ResidueReportBody {
    data: ResidueReportData,
}

#[utoipa::path(
    get,
    path = "/residue-report",
    operation_id = "inventory_residue_report_get",
    tag = "inventory",
    security(("session" = []), ("integration_key" = [])),
    params(ResidueReportQuery),
    responses(
        (status = 200, description = "The residue of the cleaning in the company's own stock, by Brasília's days, `from` and `to` included. One row per product that receives a grain's residue now, by name, and, while it shows a figure, per other one that a cleaning ever entered or that a partner still owes: residue only typed by hand leaves the report once no grain goes into its product. A movement undone and the one that undid it count in none. Partners' balances are in `GET /grain-debts`. Grain merchants only", body = ResidueReportBody),
        (status = 400, description = "Malformed query or a missing date (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `movement:read` or `stock_balance:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The active company is not a grain merchant (`not_found`)", body = ErrorBody),
        (status = 422, description = "The period ends before it starts, or is longer than 366 days (`invalid` on `to`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): State<Arc<ResidueSettingUseCases>>,
    actor: Actor,
    ApiQuery(query): ApiQuery<ResidueReportQuery>,
) -> Result<Json<ResidueReportBody>, UseCaseError> {
    let report = usecases
        .report
        .handle(
            &actor,
            ResidueReportRequest {
                from: query.from,
                to: query.to,
            },
        )
        .await?
        .data;
    Ok(Json(ResidueReportBody {
        data: ResidueReportData {
            ever_produced: report.ever_produced,
            products: report
                .products
                .into_iter()
                .map(ResidueReportProductData::from)
                .collect(),
        },
    }))
}
