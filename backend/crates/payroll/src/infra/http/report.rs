use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PayrollState;
use crate::application::usecases::costs::{GetEmployerCostsRequest, SectorCost};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SectorCostQuery {
    /// The first day of the month.
    #[param(example = "2026-10-01")]
    competence: NaiveDate,
}

/// The employer cost of one sector (cost center) in the month.
#[derive(Serialize, ToSchema)]
pub struct SectorCostData {
    cost_center_id: Uuid,
    #[schema(example = "Silo 3")]
    name: String,
    #[schema(example = "silo")]
    kind: String,
    /// The sector was removed after it had a cost.
    removed: bool,
    /// Cents; `null` when the whole cost is one person's and the caller lacks `payroll:read`.
    #[schema(required = true, example = 520_000)]
    amount: Option<i64>,
    /// The whole cost is one person's.
    single_person: bool,
    /// Someone here has no sector nor division, or a default with a removed sector.
    pending: bool,
}

impl SectorCostData {
    fn new(sector: &SectorCost) -> Self {
        Self {
            cost_center_id: sector.cost_center.id(),
            name: sector.cost_center.name().as_str().to_string(),
            kind: sector.cost_center.kind().as_str().to_string(),
            removed: sector.cost_center.deleted_at().is_some(),
            amount: sector.amount,
            single_person: sector.single_person,
            pending: sector.pending,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SectorCostMeta {
    competence: NaiveDate,
    /// The sum of the amounts shown, never the hidden ones.
    total: i64,
    /// How many sectors have their amount hidden.
    hidden: usize,
    /// Some charge of the month still has no guide.
    estimated: bool,
}

#[derive(Serialize, ToSchema)]
pub struct SectorCostBody {
    data: Vec<SectorCostData>,
    meta: SectorCostMeta,
}

#[utoipa::path(
    get,
    path = "/payroll/reports/cost-centers",
    operation_id = "payroll_cost_center_report",
    tag = "payroll",
    security(("session" = [])),
    params(SectorCostQuery),
    responses(
        (status = 200, description = "The month's employer cost (earnings, charges and provisions) of each sector with one, by name; no employee is named", body = SectorCostBody),
        (status = 403, description = "Missing `payroll_summary:read` and `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Not the first day of a month (`invalid`)", body = ErrorBody),
    )
)]
pub async fn cost_centers(
    State(usecases): PayrollState,
    actor: Actor,
    ApiQuery(query): ApiQuery<SectorCostQuery>,
) -> Result<Json<SectorCostBody>, UseCaseError> {
    let costs = usecases
        .costs
        .by_sector(
            &actor,
            GetEmployerCostsRequest {
                competence: query.competence,
            },
        )
        .await?;
    Ok(Json(SectorCostBody {
        data: costs.sectors.iter().map(SectorCostData::new).collect(),
        meta: SectorCostMeta {
            competence: costs.competence.first_day(),
            total: costs.total,
            hidden: costs.hidden,
            estimated: costs.estimated,
        },
    }))
}
