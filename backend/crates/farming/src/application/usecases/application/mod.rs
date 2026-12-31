pub mod apply_stock_result;
pub mod cancel;
pub mod get;
pub mod list;
pub mod register;
pub mod resend;

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use chrono_tz::America::Sao_Paulo;
use serde_json::{Value, json};
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, FieldApplicationItem, FieldApplicationStockRequested,
};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::ports::product_catalog::{CatalogProduct, ProductCatalog};
use crate::application::ports::stock_directory::StockDirectory;
use crate::application::repositories::traits::application_repository::ApplicationRepository;
use crate::application::repositories::traits::field_repository::FieldRepository;
use crate::application::repositories::traits::machine_repository::MachineRepository;
use crate::application::repositories::traits::planting_repository::PlantingRepository;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::application::usecases::{Lookups, PlantingDetails, planting_details};
use crate::enterprise::entities::application::Application;

#[derive(Clone)]
pub struct ApplicationDeps {
    pub properties: Arc<dyn PropertyRepository>,
    pub fields: Arc<dyn FieldRepository>,
    pub plantings: Arc<dyn PlantingRepository>,
    pub machines: Arc<dyn MachineRepository>,
    pub applications: Arc<dyn ApplicationRepository>,
    pub harvests: Arc<dyn HarvestCatalog>,
    pub products: Arc<dyn ProductCatalog>,
    pub stock: Arc<dyn StockDirectory>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplicationDetails {
    pub application: Application,
    pub planting: Option<PlantingDetails>,
    pub machine_name: Option<String>,
    pub products: HashMap<Uuid, CatalogProduct>,
}

impl ApplicationDetails {
    pub fn product(&self, id: Uuid) -> Option<&CatalogProduct> {
        self.products.get(&id)
    }
}

pub fn brasilia_today() -> NaiveDate {
    Utc::now().with_timezone(&Sao_Paulo).date_naive()
}

pub fn start_of(date: NaiveDate) -> DateTime<Utc> {
    date.and_time(NaiveTime::MIN)
        .and_local_timezone(Sao_Paulo)
        .earliest()
        .map_or_else(
            || date.and_time(NaiveTime::MIN).and_utc(),
            |moment| moment.with_timezone(&Utc),
        )
}

impl ApplicationDeps {
    pub(crate) async fn details(
        &self,
        company_id: Uuid,
        applications: Vec<Application>,
    ) -> Result<Vec<ApplicationDetails>, UseCaseError> {
        let mut planting_ids: Vec<Uuid> =
            applications.iter().map(Application::planting_id).collect();
        planting_ids.sort();
        planting_ids.dedup();
        let plantings = if planting_ids.is_empty() {
            Vec::new()
        } else {
            self.plantings.find_many(company_id, &planting_ids).await?
        };
        let plantings: HashMap<Uuid, PlantingDetails> = planting_details(
            Lookups {
                properties: self.properties.as_ref(),
                fields: self.fields.as_ref(),
                harvests: self.harvests.as_ref(),
            },
            company_id,
            plantings,
        )
        .await?
        .into_iter()
        .map(|details| (details.planting.id(), details))
        .collect();

        let mut machine_ids: Vec<Uuid> = applications
            .iter()
            .filter_map(Application::machine_id)
            .collect();
        machine_ids.sort();
        machine_ids.dedup();
        let machines: HashMap<Uuid, String> = if machine_ids.is_empty() {
            HashMap::new()
        } else {
            self.machines
                .find_many(company_id, &machine_ids)
                .await?
                .into_iter()
                .map(|machine| (machine.id(), machine.name().to_string()))
                .collect()
        };

        let mut product_ids: Vec<Uuid> = applications
            .iter()
            .flat_map(|application| {
                application
                    .items()
                    .iter()
                    .map(|item| item.product_id())
                    .chain(application.rejected_product_id())
            })
            .collect();
        product_ids.sort();
        product_ids.dedup();
        let products: HashMap<Uuid, CatalogProduct> = if product_ids.is_empty() {
            HashMap::new()
        } else {
            self.products
                .find(company_id, &product_ids)
                .await?
                .into_iter()
                .map(|product| (product.id, product))
                .collect()
        };

        Ok(applications
            .into_iter()
            .map(|application| {
                let mine = application
                    .items()
                    .iter()
                    .map(|item| item.product_id())
                    .chain(application.rejected_product_id())
                    .filter_map(|id| products.get(&id).map(|product| (id, product.clone())))
                    .collect();
                ApplicationDetails {
                    planting: plantings.get(&application.planting_id()).cloned(),
                    machine_name: application
                        .machine_id()
                        .and_then(|id| machines.get(&id).cloned()),
                    products: mine,
                    application,
                }
            })
            .collect())
    }

    async fn one(
        &self,
        company_id: Uuid,
        application: Application,
    ) -> Result<ApplicationDetails, UseCaseError> {
        let mut details = self.details(company_id, vec![application]).await?;
        Ok(details.remove(0))
    }

    async fn require_stock(
        &self,
        application: &Application,
        products: &HashMap<Uuid, CatalogProduct>,
    ) -> Result<(), UseCaseError> {
        for item in application.items() {
            let quantity = self
                .stock
                .quantity(application.company_id(), item.product_id(), None, None)
                .await?;
            if quantity < item.quantity() {
                let name = products
                    .get(&item.product_id())
                    .map_or("um produto", |product| product.name.as_str());
                return Err(DomainError::Rule {
                    code: "insufficient_stock",
                    message: format!("Saldo insuficiente de {name} no estoque."),
                }
                .into());
            }
        }
        Ok(())
    }
}

fn stock_requested(actor: &Actor, application: &Application, harvest_id: Uuid) -> EventEnvelope {
    EventEnvelope::new(
        actor,
        &FieldApplicationStockRequested {
            application_id: application.id(),
            company_id: application.company_id(),
            harvest_id,
            occurred_at: start_of(application.started_on()),
            items: application
                .items()
                .iter()
                .map(|item| FieldApplicationItem {
                    product_id: item.product_id(),
                    quantity: item.quantity(),
                })
                .collect(),
        },
    )
}

fn application_state(application: &Application) -> Value {
    json!({
        "planting_id": application.planting_id(),
        "started_on": application.started_on(),
        "ended_on": application.ended_on(),
        "applied_area_m2": application.applied_area_m2(),
        "area_per_pump_m2": application.area_per_pump_m2(),
        "operation": application.operation().map(|operation| operation.as_str()),
        "machine_id": application.machine_id(),
        "notes": application.notes(),
        "items": application.items().iter().map(|item| json!({
            "product_id": item.product_id(),
            "dose_per_area": item.dose_per_area(),
            "dose_area_unit": item.dose_area_unit().as_str(),
            "quantity": item.quantity(),
            "movement_id": item.movement_id(),
            "cost": item.cost(),
        })).collect::<Vec<_>>(),
        "stock_status": application.stock_status().as_str(),
        "stock_rejection": application.stock_rejection(),
        "rejected_product_id": application.rejected_product_id(),
    })
}

fn stock_state(application: &Application) -> Value {
    json!({
        "stock_status": application.stock_status().as_str(),
        "stock_rejection": application.stock_rejection(),
        "rejected_product_id": application.rejected_product_id(),
        "items": application.items().iter().map(|item| json!({
            "product_id": item.product_id(),
            "movement_id": item.movement_id(),
            "cost": item.cost(),
        })).collect::<Vec<_>>(),
    })
}

fn application_action(
    actor: &Actor,
    usecase: &str,
    before: Option<&Application>,
    after: &Application,
) -> ActionPerformed {
    let action = ActionPerformed::new(
        actor,
        &format!("farming.application.{usecase}"),
        "application",
        after.id(),
    )
    .after(application_state(after))
    .personal_fields(["/notes"]);
    match before {
        Some(before) => action.before(application_state(before)),
        None => action,
    }
}
