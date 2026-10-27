use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::finance_directory::{FinanceDirectory, PlantingExpense};
use crate::application::usecases::application::{ApplicationDeps, ApplicationDetails};
use crate::application::usecases::{Lookups, PlantingDetails, planting_details};
use crate::enterprise::value_objects::area_unit::AreaUnit;

pub struct PlantingCostsRequest {
    pub id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostPerArea {
    pub hectare: Option<i64>,
    pub alqueire_paulista: Option<i64>,
    pub alqueire_mineiro: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantingCosts {
    pub planting: PlantingDetails,
    pub applications: Vec<ApplicationDetails>,
    pub expenses: Vec<PlantingExpense>,
    pub applications_total: i64,
    pub expenses_total: i64,
    pub total: i64,
    pub cost_per_area: CostPerArea,
}

pub struct PlantingCostsResponse {
    pub data: PlantingCosts,
}

pub struct PlantingCostsUseCase {
    deps: ApplicationDeps,
    finance: Arc<dyn FinanceDirectory>,
}

fn per_area(total: i64, unit: AreaUnit, planted_area_m2: i64) -> Option<i64> {
    if planted_area_m2 == 0 {
        return None;
    }
    let value = (i128::from(total) * i128::from(unit.square_meters()) * 2
        + i128::from(planted_area_m2))
        / (i128::from(planted_area_m2) * 2);
    i64::try_from(value).ok()
}

impl PlantingCostsUseCase {
    pub fn new(deps: ApplicationDeps, finance: Arc<dyn FinanceDirectory>) -> Self {
        Self { deps, finance }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PlantingCostsRequest,
    ) -> Result<PlantingCostsResponse, UseCaseError> {
        actor.require("field_cost:read")?;
        let company_id = actor.company_id();

        let planting = self
            .deps
            .plantings
            .find(company_id, request.id)
            .await?
            .filter(|planting| !planting.is_removed())
            .ok_or(UseCaseError::NotFound("planting"))?;
        let planted_area_m2 = planting.planted_area_m2();
        let applications = self
            .deps
            .applications
            .posted(company_id, planting.id())
            .await?;
        let applications = self.deps.details(company_id, applications).await?;
        let mut expenses = self
            .finance
            .planting_expenses(company_id, &[planting.id()])
            .await?;
        expenses.sort_by_key(|expense| (expense.date, expense.id));
        let planting = planting_details(
            Lookups {
                properties: self.deps.properties.as_ref(),
                fields: self.deps.fields.as_ref(),
                harvests: self.deps.harvests.as_ref(),
            },
            company_id,
            vec![planting],
        )
        .await?
        .remove(0);

        let applications_total: i64 = applications
            .iter()
            .map(|details| details.application.cost())
            .sum();
        let expenses_total: i64 = expenses.iter().map(|expense| expense.amount).sum();
        let total = applications_total + expenses_total;

        Ok(PlantingCostsResponse {
            data: PlantingCosts {
                planting,
                applications,
                expenses,
                applications_total,
                expenses_total,
                total,
                cost_per_area: CostPerArea {
                    hectare: per_area(total, AreaUnit::Hectare, planted_area_m2),
                    alqueire_paulista: per_area(total, AreaUnit::AlqueirePaulista, planted_area_m2),
                    alqueire_mineiro: per_area(total, AreaUnit::AlqueireMineiro, planted_area_m2),
                },
            },
        })
    }
}
