pub mod get;
pub mod list;
pub mod purge;
pub mod register;
pub mod remove;
pub mod update;

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::field_repository::FieldRepository;
use crate::application::repositories::traits::harvest_record_repository::HarvestRecordRepository;
use crate::application::repositories::traits::planting_repository::PlantingRepository;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::application::usecases::{Lookups, planting_details};
use crate::enterprise::entities::harvest_record::HarvestRecord;

#[derive(Clone)]
pub struct HarvestRecordDeps {
    pub properties: Arc<dyn PropertyRepository>,
    pub fields: Arc<dyn FieldRepository>,
    pub plantings: Arc<dyn PlantingRepository>,
    pub harvest_records: Arc<dyn HarvestRecordRepository>,
    pub harvests: Arc<dyn HarvestCatalog>,
    pub partners: Arc<dyn PartnerDirectory>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarvestRecordDetails {
    pub record: HarvestRecord,
    pub field_id: Option<Uuid>,
    pub field_name: Option<String>,
    pub property_name: Option<String>,
    pub harvest_id: Option<Uuid>,
    pub harvest_name: Option<String>,
    pub destination_name: Option<String>,
}

impl HarvestRecordDeps {
    async fn details(
        &self,
        company_id: Uuid,
        records: Vec<HarvestRecord>,
    ) -> Result<Vec<HarvestRecordDetails>, UseCaseError> {
        let mut planting_ids: Vec<Uuid> = records.iter().map(HarvestRecord::planting_id).collect();
        planting_ids.sort();
        planting_ids.dedup();
        let plantings = if planting_ids.is_empty() {
            Vec::new()
        } else {
            self.plantings.find_many(company_id, &planting_ids).await?
        };
        let plantings: HashMap<Uuid, _> = planting_details(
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
        let mut destination_ids: Vec<Uuid> = records
            .iter()
            .filter_map(HarvestRecord::destination_id)
            .collect();
        destination_ids.sort();
        destination_ids.dedup();
        let names = if destination_ids.is_empty() {
            HashMap::new()
        } else {
            self.partners.names(company_id, &destination_ids).await?
        };
        Ok(records
            .into_iter()
            .map(|record| {
                let planting = plantings.get(&record.planting_id());
                HarvestRecordDetails {
                    field_id: planting.map(|details| details.planting.field_id()),
                    field_name: planting.and_then(|details| details.field_name.clone()),
                    property_name: planting.and_then(|details| details.property_name.clone()),
                    harvest_id: planting.map(|details| details.planting.harvest_id()),
                    harvest_name: planting
                        .and_then(|details| details.harvest.as_ref())
                        .map(|harvest| harvest.name.clone()),
                    destination_name: record
                        .destination_id()
                        .and_then(|id| names.get(&id).cloned()),
                    record,
                }
            })
            .collect())
    }

    async fn one(
        &self,
        company_id: Uuid,
        record: HarvestRecord,
    ) -> Result<HarvestRecordDetails, UseCaseError> {
        let mut details = self.details(company_id, vec![record]).await?;
        Ok(details.remove(0))
    }

    async fn require_destination(
        &self,
        company_id: Uuid,
        destination_id: Option<Uuid>,
    ) -> Result<(), UseCaseError> {
        match destination_id {
            Some(id) if !self.partners.exists(company_id, id).await? => {
                Err(UseCaseError::NotFound("partner"))
            }
            _ => Ok(()),
        }
    }

    async fn require_new_ticket_code(
        &self,
        actor: &Actor,
        record: &HarvestRecord,
    ) -> Result<(), UseCaseError> {
        let Some(ticket_code) = record.ticket_code() else {
            return Ok(());
        };
        let company_id = actor.company_id();
        let Some(other) = self
            .harvest_records
            .find_by_ticket_code(company_id, ticket_code, record.id())
            .await?
        else {
            return Ok(());
        };
        let place = if actor.has("field_harvest:read") {
            let other = self.one(company_id, other).await?;
            let field = other
                .field_name
                .map(|name| format!(", {name}"))
                .unwrap_or_default();
            format!(
                ": {}{field}, {} kg de peso líquido",
                other.record.harvested_on().format("%d/%m/%Y"),
                kilos(other.record.net_grams())
            )
        } else {
            String::new()
        };
        Err(UseCaseError::FieldRule {
            code: "ticket_code_confirmation_required",
            field: "ticket_code",
            message: format!(
                "O ticket {ticket_code} já está em outra colheita{place}. Confirme para salvar assim mesmo."
            ),
        })
    }

    async fn active(&self, actor: &Actor, id: Uuid) -> Result<HarvestRecord, UseCaseError> {
        self.harvest_records
            .find(actor.company_id(), id)
            .await?
            .filter(|record| !record.is_removed())
            .ok_or(UseCaseError::NotFound("harvest_record"))
    }
}

fn require_weight_confirmation(
    record: &HarvestRecord,
    weight_confirmed: bool,
) -> Result<(), UseCaseError> {
    if weight_confirmed || !record.needs_weight_confirmation() {
        return Ok(());
    }
    Err(UseCaseError::FieldRule {
        code: "weight_confirmation_required",
        field: "net_grams",
        message: "Confirme o peso líquido: é de 60.000 kg ou mais.".to_string(),
    })
}

fn kilos(grams: i64) -> String {
    let whole = (grams / 1_000).to_string();
    let mut text = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            text.push('.');
        }
        text.push(digit);
    }
    let rest = format!("{:03}", grams % 1_000);
    match rest.trim_end_matches('0') {
        "" => text,
        rest => format!("{text},{rest}"),
    }
}

fn record_state(record: &HarvestRecord) -> Value {
    json!({
        "planting_id": record.planting_id(),
        "harvested_on": record.harvested_on(),
        "net_grams": record.net_grams(),
        "final_grams": record.final_grams(),
        "destination_id": record.destination_id(),
        "ticket_code": record.ticket_code(),
        "notes": record.notes(),
        "deleted_at": record.deleted_at(),
    })
}

fn record_action(
    actor: &Actor,
    usecase: &str,
    before: Option<&HarvestRecord>,
    after: Option<&HarvestRecord>,
) -> ActionPerformed {
    let id = after.or(before).map(HarvestRecord::id).unwrap_or_default();
    let mut subjects: Vec<Uuid> = before
        .into_iter()
        .chain(after)
        .filter_map(HarvestRecord::destination_id)
        .collect();
    subjects.sort();
    subjects.dedup();
    let mut action = ActionPerformed::new(
        actor,
        &format!("farming.harvest_record.{usecase}"),
        "harvest_record",
        id,
    )
    .personal_fields(["/notes"])
    .subject_ids(subjects);
    if let Some(before) = before {
        action = action.before(record_state(before));
    }
    if let Some(after) = after {
        action = action.after(record_state(after));
    }
    action
}

#[cfg(test)]
mod tests {
    use super::kilos;

    #[test]
    fn grams_show_as_kilograms_with_the_decimals_they_have() {
        assert_eq!(kilos(500), "0,5");
        assert_eq!(kilos(999_000), "999");
        assert_eq!(kilos(30_000_000), "30.000");
        assert_eq!(kilos(100_000_010), "100.000,01");
    }
}
