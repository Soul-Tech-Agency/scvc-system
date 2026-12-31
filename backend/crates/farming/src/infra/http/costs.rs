use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::FarmingState;
use super::application::ApplicationData;
use super::planting::PlantingData;
use crate::application::usecases::figures::Figures;
use crate::application::usecases::harvest_comparison::{
    HarvestComparison, HarvestComparisonRequest,
};
use crate::application::usecases::planting_costs::{PlantingCosts, PlantingCostsRequest};

#[derive(Debug, Serialize, ToSchema)]
pub struct PlantingExpenseData {
    #[schema(example = "title")]
    kind: String,
    id: Uuid,
    #[schema(example = "Pulverização aérea")]
    description: String,
    #[schema(required = true, example = "Serviços")]
    category_name: Option<String>,
    #[schema(example = "2025-11-10")]
    date: NaiveDate,
    #[schema(example = 1_200_000)]
    amount: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PlantingCostsData {
    planting: PlantingData,
    applications: Vec<ApplicationData>,
    expenses: Vec<PlantingExpenseData>,
    #[schema(example = 50_000)]
    applications_total: i64,
    #[schema(example = 1_200_000)]
    expenses_total: i64,
    /// The interest and fines paid on the expenses. In no other figure.
    #[schema(example = 15_000)]
    interest_total: i64,
    /// Payroll is in no figure for this reader (no `payroll:read`, or the assistant).
    payroll_hidden: bool,
    #[serde(flatten)]
    figures: PlantingFiguresData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PlantingFiguresData {
    #[schema(example = 2_420_000)]
    planted_area_m2: i64,
    #[schema(example = 65_340_000)]
    total: i64,
    #[schema(required = true, example = 270_000)]
    cost_per_hectare: Option<i64>,
    #[schema(required = true, example = 653_400)]
    cost_per_alqueire_paulista: Option<i64>,
    #[schema(required = true, example = 1_306_800)]
    cost_per_alqueire_mineiro: Option<i64>,
    #[schema(example = 900_000_000)]
    net_grams: i64,
    #[schema(example = 871_200_000)]
    final_grams: i64,
    #[schema(required = true, example = 1_452_000)]
    sacks: Option<i64>,
    #[schema(required = true, example = 6_000)]
    sacks_per_hectare: Option<i64>,
    #[schema(required = true, example = 14_520)]
    sacks_per_alqueire_paulista: Option<i64>,
    #[schema(required = true, example = 29_040)]
    sacks_per_alqueire_mineiro: Option<i64>,
    #[schema(required = true, example = 4_500)]
    cost_per_sack: Option<i64>,
}

impl From<&Figures> for PlantingFiguresData {
    fn from(figures: &Figures) -> Self {
        Self {
            planted_area_m2: figures.planted_area_m2,
            total: figures.total,
            cost_per_hectare: figures.cost_per_area.hectare,
            cost_per_alqueire_paulista: figures.cost_per_area.alqueire_paulista,
            cost_per_alqueire_mineiro: figures.cost_per_area.alqueire_mineiro,
            net_grams: figures.net_grams,
            final_grams: figures.final_grams,
            sacks: figures.sacks,
            sacks_per_hectare: figures.sacks_per_area.hectare,
            sacks_per_alqueire_paulista: figures.sacks_per_area.alqueire_paulista,
            sacks_per_alqueire_mineiro: figures.sacks_per_area.alqueire_mineiro,
            cost_per_sack: figures.cost_per_sack,
        }
    }
}

impl From<&PlantingCosts> for PlantingCostsData {
    fn from(costs: &PlantingCosts) -> Self {
        Self {
            planting: (&costs.planting).into(),
            applications: costs
                .applications
                .iter()
                .map(ApplicationData::from)
                .collect(),
            expenses: costs
                .expenses
                .iter()
                .map(|expense| PlantingExpenseData {
                    kind: expense.kind.clone(),
                    id: expense.id,
                    description: expense.description.clone(),
                    category_name: expense.category_name.clone(),
                    date: expense.date,
                    amount: expense.amount,
                })
                .collect(),
            applications_total: costs.applications_total,
            expenses_total: costs.expenses_total,
            interest_total: costs.interest_total,
            payroll_hidden: costs.payroll_hidden,
            figures: (&costs.figures).into(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PlantingCostsBody {
    data: PlantingCostsData,
}

#[utoipa::path(
    get,
    path = "/plantings/{id}/costs",
    operation_id = "farming_planting_costs",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The plantio's id")),
    responses(
        (status = 200, description = "The plantio's cost in its safra: its `Posted` applications (newest first, with dates, operation, products, doses, quantities, and costs), its `finance` expenses (by date), the totals, the cost per ha, per alqueire paulista, and per alqueire mineiro in cents, the colheitas' weights in grams, the sacas and sacas per area in hundredths of a saca, and the cost per saca in cents (`null` without colheita)", body = PlantingCostsBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field_cost:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such plantio in the company, it was removed, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn planting_costs(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PlantingCostsBody>, UseCaseError> {
    let response = usecases
        .planting_costs
        .handle(&actor, PlantingCostsRequest { id })
        .await?;
    Ok(Json(PlantingCostsBody {
        data: (&response.data).into(),
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestComparisonRowData {
    planting_id: Uuid,
    field_id: Uuid,
    #[schema(required = true, example = "Talhão A")]
    field_name: Option<String>,
    #[schema(required = true, example = "Paraúna")]
    property_name: Option<String>,
    #[serde(flatten)]
    figures: PlantingFiguresData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestComparisonData {
    harvest_id: Uuid,
    #[schema(example = "Soja 2025/26")]
    harvest_name: String,
    #[schema(example = "soybean")]
    crop: String,
    #[schema(required = true, example = "second")]
    season: Option<String>,
    rows: Vec<HarvestComparisonRowData>,
    totals: PlantingFiguresData,
    /// The products of the plantios' applications. With `used_outside_fields`, the harvest's costs.
    #[schema(example = 50_000)]
    applications_total: i64,
    /// The interest and fines paid on the plantios' expenses. In no other figure.
    #[schema(example = 15_000)]
    interest_total: i64,
    /// The products used in the safra without an application. In no other figure.
    #[schema(example = 7_000)]
    used_outside_fields: i64,
    /// The expenses dated in the safra that are of no plantio, never payroll. In no other figure.
    #[schema(example = 23_000)]
    general_expenses: i64,
    /// Payroll is in no figure for this reader (no `payroll:read`, or the assistant).
    payroll_hidden: bool,
}

impl From<&HarvestComparison> for HarvestComparisonData {
    fn from(comparison: &HarvestComparison) -> Self {
        Self {
            harvest_id: comparison.harvest.id,
            harvest_name: comparison.harvest.name.clone(),
            crop: comparison.harvest.crop.clone(),
            season: comparison.harvest.season.clone(),
            rows: comparison
                .rows
                .iter()
                .map(|row| HarvestComparisonRowData {
                    planting_id: row.planting.planting.id(),
                    field_id: row.planting.planting.field_id(),
                    field_name: row.planting.field_name.clone(),
                    property_name: row.planting.property_name.clone(),
                    figures: (&row.figures).into(),
                })
                .collect(),
            totals: (&comparison.totals).into(),
            applications_total: comparison.applications_total,
            interest_total: comparison.interest_total,
            used_outside_fields: comparison.used_outside_fields,
            general_expenses: comparison.general_expenses,
            payroll_hidden: comparison.payroll_hidden,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HarvestComparisonBody {
    data: HarvestComparisonData,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HarvestComparisonQuery {
    harvest_id: Uuid,
}

#[utoipa::path(
    get,
    path = "/farming/reports/harvest",
    operation_id = "farming_harvest_comparison",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(HarvestComparisonQuery),
    responses(
        (status = 200, description = "The safra's comparison: one row per plantio not removed, by the propriedade's name (none first) and the talhão's, with its area, cost, cost per area, sacas, sacas per area, and cost per saca (`null` without colheita), and the same figures over the safra's totals", body = HarvestComparisonBody),
        (status = 400, description = "Malformed or missing `harvest_id` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field_cost:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such safra in the company, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "A total that does not fit (`planting_cost_overflow`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn harvest_comparison(
    State(usecases): FarmingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<HarvestComparisonQuery>,
) -> Result<Json<HarvestComparisonBody>, UseCaseError> {
    let response = usecases
        .harvest_comparison
        .handle(
            &actor,
            HarvestComparisonRequest {
                harvest_id: query.harvest_id,
            },
        )
        .await?;
    Ok(Json(HarvestComparisonBody {
        data: (&response.data).into(),
    }))
}
