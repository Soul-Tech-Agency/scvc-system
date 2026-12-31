use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};

use crate::application::repositories::traits::owner_exit_repository::OwnerExitTotal;
use crate::application::usecases::movement::at_grain_merchants::{
    ExitsAtGrainMerchantsRequest, ExitsAtGrainMerchantsUseCase, FarmExit, GrainMerchantExits,
    GrainMerchantLine,
};

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum GrainMerchantExitsStatusData {
    Ok,
    Forbidden,
    PartnerRemoved,
    DocumentMismatch,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainMerchantExitData {
    day: NaiveDate,
    #[schema(example = "Soja")]
    product_name: String,
    #[schema(example = 30_000_000)]
    quantity: i64,
    by_ticket: bool,
    #[schema(required = true, example = "4521")]
    ticket_code: Option<String>,
    undone: bool,
}

impl From<FarmExit> for GrainMerchantExitData {
    fn from(exit: FarmExit) -> Self {
        Self {
            day: exit.day,
            product_name: exit.product_name,
            quantity: exit.quantity,
            by_ticket: exit.by_ticket,
            ticket_code: exit.ticket_code,
            undone: exit.undone,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainMerchantExitTotalData {
    #[schema(example = "Soja")]
    product_name: String,
    #[schema(example = 36_000_000)]
    quantity: i64,
}

impl From<OwnerExitTotal> for GrainMerchantExitTotalData {
    fn from(total: OwnerExitTotal) -> Self {
        Self {
            product_name: total.product_name,
            quantity: total.quantity,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainMerchantExitsData {
    #[schema(example = "Cerealista Central")]
    name: String,
    status: GrainMerchantExitsStatusData,
    #[schema(required = true, example = 1)]
    recent_count: Option<i64>,
    #[schema(required = true, example = 30)]
    standing_count: Option<i64>,
    lines: Vec<GrainMerchantExitData>,
    more: bool,
    totals: Vec<GrainMerchantExitTotalData>,
}

impl From<GrainMerchantLine> for GrainMerchantExitsData {
    fn from(line: GrainMerchantLine) -> Self {
        let without_exits = |name, status| Self {
            name,
            status,
            recent_count: None,
            standing_count: None,
            lines: Vec::new(),
            more: false,
            totals: Vec::new(),
        };
        let name = line.grain_merchant_name;
        match line.exits {
            GrainMerchantExits::Forbidden => {
                without_exits(name, GrainMerchantExitsStatusData::Forbidden)
            }
            GrainMerchantExits::PartnerRemoved => {
                without_exits(name, GrainMerchantExitsStatusData::PartnerRemoved)
            }
            GrainMerchantExits::DocumentMismatch => {
                without_exits(name, GrainMerchantExitsStatusData::DocumentMismatch)
            }
            GrainMerchantExits::Found {
                count,
                lines,
                more,
                totals,
            } => Self {
                name,
                status: GrainMerchantExitsStatusData::Ok,
                recent_count: Some(count.recent),
                standing_count: Some(count.standing),
                lines: lines.into_iter().map(GrainMerchantExitData::from).collect(),
                more,
                totals: totals
                    .into_iter()
                    .map(GrainMerchantExitTotalData::from)
                    .collect(),
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GrainMerchantExitsBody {
    data: Vec<GrainMerchantExitsData>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct GrainMerchantExitsQuery {
    #[param(example = "2026-10-01T00:00:00-03:00")]
    from: Option<DateTime<Utc>>,
    #[param(example = "2026-10-31T23:59:59-03:00")]
    to: Option<DateTime<Utc>>,
}

#[utoipa::path(
    get,
    path = "/movements/at-grain-merchants",
    operation_id = "inventory_movement_at_grain_merchants",
    tag = "inventory",
    security(("session" = [])),
    params(GrainMerchantExitsQuery),
    responses(
        (status = 200, description = "The farm's own grain that left each grain merchant linked to it (the active company is the farm), one item per link. `status` is the first that applies: `forbidden` (the reader lacks `movement:read` there), `partner_removed`, `document_mismatch` (the link's partner no longer has the farm's document), or `ok`. `lines` has the 100 newest exits out of the farm's balance there in the period, by a ticket (one line even out of several harvests) or typed by hand; `more` says there are others, and `totals` sums the whole period by product, those others too and the undone ones out. `from` and `to` are ISO 8601 times with an offset (`+` encoded as `%2B`), both included; `day` is the exit's date in Brasília and `quantity` is in grams. An exit undone there stays, `undone`. `ticket_code` is `null` for an exit typed by hand (`by_ticket` false), a removed ticket, or a reader without `ticket:read` there. `recent_count` is how many exits registered there in the last 7 days were not undone, whatever the period, and `standing_count` how many of any day; both `null` unless `ok`", body = GrainMerchantExitsBody),
        (status = 400, description = "Malformed query, such as a time without its offset (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `movement:read`, or not a user, such as an integration key (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid period (`to` before `from`; `invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecase): State<Arc<ExitsAtGrainMerchantsUseCase>>,
    actor: Actor,
    ApiQuery(query): ApiQuery<GrainMerchantExitsQuery>,
) -> Result<Json<GrainMerchantExitsBody>, UseCaseError> {
    let response = usecase
        .handle(
            &actor,
            ExitsAtGrainMerchantsRequest {
                from: query.from,
                to: query.to,
            },
        )
        .await?;
    Ok(Json(GrainMerchantExitsBody {
        data: response
            .data
            .into_iter()
            .map(GrainMerchantExitsData::from)
            .collect(),
    }))
}
