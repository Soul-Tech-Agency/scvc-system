use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde::Serialize;
use shared_kernel::http::{ApiPath, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::FarmingState;
use super::application::ApplicationData;
use super::planting::PlantingData;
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
    #[schema(example = 1_250_000)]
    total: i64,
    #[schema(required = true, example = 5_165)]
    cost_per_hectare: Option<i64>,
    #[schema(required = true, example = 12_500)]
    cost_per_alqueire_paulista: Option<i64>,
    #[schema(required = true, example = 25_000)]
    cost_per_alqueire_mineiro: Option<i64>,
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
            total: costs.total,
            cost_per_hectare: costs.cost_per_area.hectare,
            cost_per_alqueire_paulista: costs.cost_per_area.alqueire_paulista,
            cost_per_alqueire_mineiro: costs.cost_per_area.alqueire_mineiro,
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
        (status = 200, description = "The plantio's cost in its safra: its `Posted` applications (newest first, with dates, operation, products, doses, quantities, and costs), its `finance` expenses (by date), the totals, and the cost per ha, per alqueire paulista, and per alqueire mineiro in cents", body = PlantingCostsBody),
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
