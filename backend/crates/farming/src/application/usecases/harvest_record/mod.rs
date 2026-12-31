pub mod get;
pub mod list;
pub mod merchant_tickets;
pub mod purge;
pub mod register;
pub mod remove;
pub mod update;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::grain_merchant_tickets::{
    GrainMerchantTickets, LinkedMerchant, MerchantTicket,
};
use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::field_repository::FieldRepository;
use crate::application::repositories::traits::harvest_record_repository::HarvestRecordRepository;
use crate::application::repositories::traits::planting_repository::PlantingRepository;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::application::usecases::{Lookups, planting_details};
use crate::enterprise::entities::harvest_record::{HarvestRecord, LinkedTicket};

#[derive(Clone)]
pub struct HarvestRecordDeps {
    pub properties: Arc<dyn PropertyRepository>,
    pub fields: Arc<dyn FieldRepository>,
    pub plantings: Arc<dyn PlantingRepository>,
    pub harvest_records: Arc<dyn HarvestRecordRepository>,
    pub harvests: Arc<dyn HarvestCatalog>,
    pub partners: Arc<dyn PartnerDirectory>,
    pub tickets: Arc<dyn GrainMerchantTickets>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TicketChoice {
    pub grain_merchant_id: Uuid,
    pub id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketState {
    Same,
    /// The grain merchant corrected the ticket after it was chosen.
    Changed,
    /// The ticket was undone, removed, or is no longer the farm's.
    Gone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketDetails {
    pub grain_merchant_name: Option<String>,
    /// `None` when the reader cannot see the grain merchant's tickets.
    pub state: Option<TicketState>,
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
    /// `None` for an integration key too.
    pub ticket: Option<TicketDetails>,
}

impl HarvestRecordDeps {
    async fn details(
        &self,
        actor: &Actor,
        records: Vec<HarvestRecord>,
    ) -> Result<Vec<HarvestRecordDetails>, UseCaseError> {
        let company_id = actor.company_id();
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
        let mut tickets = self.ticket_details(actor, &records).await?;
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
                    ticket: tickets.remove(&record.id()),
                    record,
                }
            })
            .collect())
    }

    async fn one(
        &self,
        actor: &Actor,
        record: HarvestRecord,
    ) -> Result<HarvestRecordDetails, UseCaseError> {
        let mut details = self.details(actor, vec![record]).await?;
        Ok(details.remove(0))
    }

    async fn ticket_details(
        &self,
        actor: &Actor,
        records: &[HarvestRecord],
    ) -> Result<HashMap<Uuid, TicketDetails>, UseCaseError> {
        if actor.user_id().is_none() || records.iter().all(|record| record.ticket().is_none()) {
            return Ok(HashMap::new());
        }
        let merchants = self.tickets.linked_to(actor.company_id()).await?;
        let mut current: HashMap<Uuid, MerchantTicket> = HashMap::new();
        let mut read: HashSet<Uuid> = HashSet::new();
        for merchant in &merchants {
            let mut ids: Vec<Uuid> = records
                .iter()
                .filter_map(HarvestRecord::ticket)
                .filter(|ticket| ticket.company_id == merchant.company_id)
                .map(|ticket| ticket.id)
                .collect();
            ids.sort();
            ids.dedup();
            if ids.is_empty()
                || merchant.document_mismatch
                || !self.reads_tickets(actor, merchant).await?
            {
                continue;
            }
            read.insert(merchant.company_id);
            let found = self.tickets.find(merchant, &ids).await?;
            current.extend(found.into_iter().map(|ticket| (ticket.id, ticket)));
        }
        Ok(records
            .iter()
            .filter_map(|record| record.ticket().map(|ticket| (record.id(), ticket)))
            .map(|(record_id, ticket)| {
                let details = TicketDetails {
                    grain_merchant_name: merchants
                        .iter()
                        .find(|merchant| merchant.company_id == ticket.company_id)
                        .map(|merchant| merchant.name.clone()),
                    state: read
                        .contains(&ticket.company_id)
                        .then(|| ticket_state(ticket, current.get(&ticket.id))),
                };
                (record_id, details)
            })
            .collect())
    }

    /// Only a person who also reads the tickets in the grain merchant: never an integration key,
    /// nor the assistant.
    async fn reads_tickets(
        &self,
        actor: &Actor,
        merchant: &LinkedMerchant,
    ) -> Result<bool, UseCaseError> {
        match person(actor) {
            Some(user_id) if !merchant.partner_removed => {
                self.tickets.allows(merchant.company_id, user_id).await
            }
            _ => Ok(false),
        }
    }

    async fn chosen_ticket(
        &self,
        actor: &Actor,
        choice: TicketChoice,
    ) -> Result<LinkedTicket, UseCaseError> {
        if person(actor).is_none() {
            return Err(UseCaseError::Forbidden(TICKET_READ));
        }
        let merchant = self
            .tickets
            .linked_to(actor.company_id())
            .await?
            .into_iter()
            .find(|merchant| {
                merchant.company_id == choice.grain_merchant_id && !merchant.document_mismatch
            })
            .ok_or(UseCaseError::NotFound("ticket"))?;
        if !self.reads_tickets(actor, &merchant).await? {
            return Err(UseCaseError::Forbidden(TICKET_READ));
        }
        self.tickets
            .find(&merchant, &[choice.id])
            .await?
            .into_iter()
            .next()
            .map(|ticket| linked(&merchant, ticket))
            .ok_or(UseCaseError::NotFound("ticket"))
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
        let chosen = record.ticket();
        let Some(ticket_code) = record
            .ticket_code()
            .or(chosen.map(|ticket| ticket.code.as_str()))
        else {
            return Ok(());
        };
        let Some(other) = self
            .harvest_records
            .find_by_ticket(
                actor.company_id(),
                ticket_code,
                chosen.map(|ticket| ticket.id),
                record.id(),
            )
            .await?
        else {
            return Ok(());
        };
        let place = if actor.has("field_harvest:read") {
            let other = self.one(actor, other).await?;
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

const TICKET_READ: &str = "ticket:read";

fn person(actor: &Actor) -> Option<Uuid> {
    match actor.caller().assistant_connection_id() {
        Some(_) => None,
        None => actor.user_id(),
    }
}

fn linked(merchant: &LinkedMerchant, ticket: MerchantTicket) -> LinkedTicket {
    LinkedTicket {
        company_id: merchant.company_id,
        id: ticket.id,
        weighed_on: ticket.weighed_on(),
        code: ticket.code,
        net_grams: ticket.net_grams,
        final_grams: ticket.final_grams,
    }
}

fn ticket_state(chosen: &LinkedTicket, current: Option<&MerchantTicket>) -> TicketState {
    match current {
        None => TicketState::Gone,
        Some(ticket)
            if ticket.code == chosen.code
                && ticket.weighed_on() == chosen.weighed_on
                && ticket.net_grams == chosen.net_grams
                && ticket.final_grams == chosen.final_grams =>
        {
            TicketState::Same
        }
        Some(_) => TicketState::Changed,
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
        "ticket": record.ticket().map(|ticket| json!({
            "company_id": ticket.company_id,
            "code": ticket.code,
            "weighed_on": ticket.weighed_on,
            "net_grams": ticket.net_grams,
            "final_grams": ticket.final_grams,
        })),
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
