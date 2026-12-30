pub mod application;
pub mod company_data;
pub mod field;
pub mod figures;
#[cfg(test)]
pub mod fixtures;
pub mod harvest_comparison;
pub mod harvest_record;
pub mod machine;
pub mod planting;
pub mod planting_costs;
pub mod property;

use std::collections::HashMap;

use shared_kernel::value_objects::PAYROLL_READ;
use shared_kernel::{Actor, CallerKind, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::finance_directory::PlantingExpense;
use crate::application::ports::harvest_catalog::{CatalogHarvest, HarvestCatalog};
use crate::application::repositories::traits::field_repository::FieldRepository;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::enterprise::entities::field::Field;
use crate::enterprise::entities::planting::Planting;
use crate::enterprise::value_objects::text::SEARCH;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDetails {
    pub field: Field,
    pub property_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantingDetails {
    pub planting: Planting,
    pub field_name: Option<String>,
    pub property_name: Option<String>,
    pub harvest: Option<CatalogHarvest>,
}

fn page_request(page: Option<u32>, per_page: Option<u32>) -> Result<PageRequest, UseCaseError> {
    Ok(PageRequest::new(page, per_page)?)
}

fn search(text: Option<&str>) -> Result<Option<String>, UseCaseError> {
    Ok(SEARCH.optional(text)?)
}

fn require_system(actor: &Actor) -> Result<(), UseCaseError> {
    match actor.caller().kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

async fn property_names(
    properties: &dyn PropertyRepository,
    company_id: Uuid,
    ids: impl Iterator<Item = Option<Uuid>>,
) -> Result<HashMap<Uuid, String>, UseCaseError> {
    let mut ids: Vec<Uuid> = ids.flatten().collect();
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(properties
        .find_many(company_id, &ids)
        .await?
        .into_iter()
        .map(|property| (property.id(), property.name().to_string()))
        .collect())
}

async fn field_details(
    properties: &dyn PropertyRepository,
    company_id: Uuid,
    fields: Vec<Field>,
) -> Result<Vec<FieldDetails>, UseCaseError> {
    let names = property_names(
        properties,
        company_id,
        fields.iter().map(Field::property_id),
    )
    .await?;
    Ok(fields
        .into_iter()
        .map(|field| FieldDetails {
            property_name: field.property_id().and_then(|id| names.get(&id).cloned()),
            field,
        })
        .collect())
}

struct Lookups<'a> {
    properties: &'a dyn PropertyRepository,
    fields: &'a dyn FieldRepository,
    harvests: &'a dyn HarvestCatalog,
}

/// The assistant never sees the payroll, whatever the member may (as `finance`'s documents).
fn sees_payroll(actor: &Actor) -> bool {
    actor.caller().assistant_connection_id().is_none() && actor.has(PAYROLL_READ)
}

/// The expenses `actor` may read: the totals are summed after it, so no subtraction gives the
/// payroll back.
fn readable_expenses(actor: &Actor, mut expenses: Vec<PlantingExpense>) -> Vec<PlantingExpense> {
    let sees_payroll = sees_payroll(actor);
    expenses.retain(|expense| sees_payroll || !expense.payroll);
    expenses
}

async fn planting_details(
    lookups: Lookups<'_>,
    company_id: Uuid,
    plantings: Vec<Planting>,
) -> Result<Vec<PlantingDetails>, UseCaseError> {
    let mut field_ids: Vec<Uuid> = plantings.iter().map(Planting::field_id).collect();
    field_ids.sort();
    field_ids.dedup();
    let mut harvest_ids: Vec<Uuid> = plantings.iter().map(Planting::harvest_id).collect();
    harvest_ids.sort();
    harvest_ids.dedup();
    let fields: HashMap<Uuid, Field> = if field_ids.is_empty() {
        HashMap::new()
    } else {
        lookups
            .fields
            .find_many(company_id, &field_ids)
            .await?
            .into_iter()
            .map(|field| (field.id(), field))
            .collect()
    };
    let harvests: HashMap<Uuid, CatalogHarvest> = if harvest_ids.is_empty() {
        HashMap::new()
    } else {
        lookups
            .harvests
            .find(company_id, &harvest_ids)
            .await?
            .into_iter()
            .map(|harvest| (harvest.id, harvest))
            .collect()
    };
    let names = property_names(
        lookups.properties,
        company_id,
        fields.values().map(Field::property_id),
    )
    .await?;
    Ok(plantings
        .into_iter()
        .map(|planting| {
            let field = fields.get(&planting.field_id());
            PlantingDetails {
                field_name: field.map(|field| field.name().to_string()),
                property_name: field
                    .and_then(Field::property_id)
                    .and_then(|id| names.get(&id).cloned()),
                harvest: harvests.get(&planting.harvest_id()).cloned(),
                planting,
            }
        })
        .collect())
}
