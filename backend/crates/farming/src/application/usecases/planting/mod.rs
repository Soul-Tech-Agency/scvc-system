pub mod get;
pub mod list;
pub mod purge;
pub mod register;
pub mod remove;
pub mod update;

use std::sync::Arc;

use serde_json::{Value, json};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::repositories::traits::application_repository::ApplicationRepository;
use crate::application::repositories::traits::field_repository::FieldRepository;
use crate::application::repositories::traits::harvest_record_repository::HarvestRecordRepository;
use crate::application::repositories::traits::planting_repository::PlantingRepository;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::application::usecases::{Lookups, PlantingDetails, planting_details};
use crate::enterprise::entities::planting::Planting;

#[derive(Clone)]
pub struct PlantingDeps {
    pub properties: Arc<dyn PropertyRepository>,
    pub fields: Arc<dyn FieldRepository>,
    pub plantings: Arc<dyn PlantingRepository>,
    pub applications: Arc<dyn ApplicationRepository>,
    pub harvest_records: Arc<dyn HarvestRecordRepository>,
    pub harvests: Arc<dyn HarvestCatalog>,
    pub finance: Arc<dyn FinanceDirectory>,
}

impl PlantingDeps {
    async fn details(
        &self,
        company_id: Uuid,
        plantings: Vec<Planting>,
    ) -> Result<Vec<PlantingDetails>, UseCaseError> {
        planting_details(
            Lookups {
                properties: self.properties.as_ref(),
                fields: self.fields.as_ref(),
                harvests: self.harvests.as_ref(),
            },
            company_id,
            plantings,
        )
        .await
    }

    async fn one(
        &self,
        company_id: Uuid,
        planting: Planting,
    ) -> Result<PlantingDetails, UseCaseError> {
        let mut details = self.details(company_id, vec![planting]).await?;
        Ok(details.remove(0))
    }

    async fn require_unused(&self, planting: &Planting) -> Result<(), UseCaseError> {
        if self
            .applications
            .in_use(planting.company_id(), planting.id())
            .await?
            || self
                .harvest_records
                .in_use(planting.company_id(), planting.id())
                .await?
        {
            return Err(Planting::in_use_error().into());
        }
        let expenses = self
            .finance
            .planting_expenses(planting.company_id(), &[planting.id()])
            .await?;
        if expenses.is_empty() {
            Ok(())
        } else {
            Err(Planting::in_use_error().into())
        }
    }
}

fn planting_state(planting: &Planting) -> Value {
    json!({
        "field_id": planting.field_id(),
        "harvest_id": planting.harvest_id(),
        "planted_area_m2": planting.planted_area_m2(),
        "planted_on": planting.planted_on(),
        "cultivar": planting.cultivar(),
        "deleted_at": planting.deleted_at(),
    })
}
