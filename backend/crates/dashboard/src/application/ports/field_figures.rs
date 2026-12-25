use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::evaluation_sources::SourceCall;
use super::finance_figures::MonthAmount;
use crate::enterprise::value_objects::month_window::MonthWindow;

/// A plantio of a harvest, with the cents of its posted applications.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantingCost {
    pub planting_id: Uuid,
    pub field_name: String,
    pub property_name: Option<String>,
    pub planted_area_m2: i64,
    pub applications: i128,
}

/// A plantio of a harvest with a colheita, with its final grams.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantingYield {
    pub planting_id: Uuid,
    pub field_name: String,
    pub property_name: Option<String>,
    pub planted_area_m2: i64,
    pub final_grams: i128,
}

#[async_trait]
pub trait FieldFigures: Send {
    /// The final grams harvested in these harvests.
    async fn harvested_by_month(
        &mut self,
        call: SourceCall,
        harvest_ids: &[Uuid],
        window: MonthWindow,
    ) -> Result<Vec<MonthAmount>, UseCaseError>;

    async fn planting_costs(
        &mut self,
        call: SourceCall,
        harvest_id: Uuid,
    ) -> Result<Vec<PlantingCost>, UseCaseError>;

    async fn planting_yields(
        &mut self,
        call: SourceCall,
        harvest_id: Uuid,
    ) -> Result<Vec<PlantingYield>, UseCaseError>;
}
