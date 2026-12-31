use std::collections::HashMap;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{HarvestRecordDeps, HarvestRecordDetails, TICKET_READ, person};
use crate::application::ports::grain_merchant_tickets::{LinkedMerchant, MerchantTicket};

const MAX_TICKETS: u8 = 100;

pub struct ListMerchantTicketsRequest {
    pub weighed_from: NaiveDate,
    pub weighed_to: NaiveDate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MerchantAccess {
    Ok,
    /// The person doesn't read the tickets in the grain merchant.
    Forbidden,
    /// The farm's partner record in the grain merchant was removed.
    PartnerRemoved,
    /// That record has another document, so its tickets aren't the farm's.
    DocumentMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedTicket {
    pub ticket: MerchantTicket,
    /// Already chosen in a colheita of the farm not removed.
    pub used: bool,
    /// Those colheitas, oldest first; empty for who has no `field_harvest:read`.
    pub uses: Vec<HarvestRecordDetails>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerchantTickets {
    pub merchant: LinkedMerchant,
    pub access: MerchantAccess,
    pub tickets: Vec<OfferedTicket>,
    /// The period has more tickets than the ones listed.
    pub more: bool,
}

pub struct ListMerchantTicketsResponse {
    pub data: Vec<MerchantTickets>,
}

pub struct ListMerchantTicketsUseCase {
    deps: HarvestRecordDeps,
}

impl ListMerchantTicketsUseCase {
    pub fn new(deps: HarvestRecordDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListMerchantTicketsRequest,
    ) -> Result<ListMerchantTicketsResponse, UseCaseError> {
        if !actor.has("field_harvest:update") {
            actor.require("field_harvest:create")?;
        }
        if person(actor).is_none() {
            return Err(UseCaseError::Forbidden(TICKET_READ));
        }
        if request.weighed_to < request.weighed_from {
            return Err(DomainError::Invalid {
                field: "weighed_to",
                message: "A data final não pode ser antes da inicial.".to_string(),
            }
            .into());
        }

        let mut data = Vec::new();
        for merchant in self.deps.tickets.linked_to(actor.company_id()).await? {
            let access = if merchant.partner_removed {
                MerchantAccess::PartnerRemoved
            } else if !self.deps.reads_tickets(actor, &merchant).await? {
                MerchantAccess::Forbidden
            } else if merchant.document_mismatch {
                MerchantAccess::DocumentMismatch
            } else {
                MerchantAccess::Ok
            };
            let mut found = if access == MerchantAccess::Ok {
                self.deps
                    .tickets
                    .search(
                        &merchant,
                        request.weighed_from,
                        request.weighed_to,
                        MAX_TICKETS + 1,
                    )
                    .await?
            } else {
                Vec::new()
            };
            let more = found.len() > usize::from(MAX_TICKETS);
            found.truncate(usize::from(MAX_TICKETS));
            let ids: Vec<Uuid> = found.iter().map(|ticket| ticket.id).collect();
            let linked = self
                .deps
                .harvest_records
                .linked_to_tickets(actor.company_id(), &ids)
                .await?;
            let mut uses: HashMap<Uuid, Vec<HarvestRecordDetails>> = HashMap::new();
            for details in self.deps.details(actor, linked).await? {
                if let Some(ticket_id) = details.record.ticket().map(|ticket| ticket.id) {
                    uses.entry(ticket_id).or_default().push(details);
                }
            }
            let reads = actor.has("field_harvest:read");
            data.push(MerchantTickets {
                merchant,
                access,
                tickets: found
                    .into_iter()
                    .map(|ticket| {
                        let uses = uses.remove(&ticket.id).unwrap_or_default();
                        OfferedTicket {
                            used: !uses.is_empty(),
                            uses: if reads { uses } else { Vec::new() },
                            ticket,
                        }
                    })
                    .collect(),
                more,
            });
        }
        Ok(ListMerchantTicketsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::TicketChoice;
    use super::super::get::{GetHarvestRecordRequest, GetHarvestRecordUseCase};
    use super::super::register::{RegisterHarvestRecordRequest, RegisterHarvestRecordUseCase};
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn march() -> ListMerchantTicketsRequest {
        ListMerchantTicketsRequest {
            weighed_from: "2026-03-01".parse().unwrap(),
            weighed_to: "2026-03-31".parse().unwrap(),
        }
    }

    #[tokio::test]
    async fn lists_the_tickets_of_the_period_only_where_the_person_reads_them() {
        let world = World::new();
        let open = world.tickets.link(world.company_id, "Cerealista A", true);
        let closed = world.tickets.link(world.company_id, "Cerealista B", false);
        world.tickets.link(Uuid::now_v7(), "Cerealista C", true);
        let last = world
            .tickets
            .ticket(&open, "2", "2026-04-01T02:59:59Z", 30_000_000);
        let first = world
            .tickets
            .ticket(&open, "1", "2026-03-01T03:00:00Z", 30_000_000);
        world
            .tickets
            .ticket(&open, "3", "2026-04-01T03:00:00Z", 30_000_000);
        world
            .tickets
            .ticket(&closed, "4", "2026-03-10T12:00:00Z", 30_000_000);
        let usecase = ListMerchantTicketsUseCase::new(world.harvest_record_deps());

        let found = usecase
            .handle(&world.member(&["field_harvest:create"]), march())
            .await
            .unwrap()
            .data;

        assert_eq!(found.len(), 2);
        assert_eq!(found[0].merchant, open);
        assert_eq!(found[0].access, MerchantAccess::Ok);
        let ids: Vec<Uuid> = found[0]
            .tickets
            .iter()
            .map(|offered| offered.ticket.id)
            .collect();
        assert_eq!(ids, [last, first]);
        assert!(!found[0].more);
        assert_eq!(found[1].merchant, closed);
        assert_eq!(found[1].access, MerchantAccess::Forbidden);
        assert!(found[1].tickets.is_empty());
    }

    #[tokio::test]
    async fn with_another_document_there_it_says_so_to_who_reads_and_no_ticket_is_the_farms() {
        let world = World::new();
        let planting = world.planting(&world.field(None, "Talhão A", 10_000), &world.soybean());
        let open = world.tickets.link(world.company_id, "Cerealista A", true);
        let closed = world.tickets.link(world.company_id, "Cerealista B", false);
        let at = "2026-03-10T12:00:00Z";
        let id = world.tickets.ticket(&open, "4521", at, 30_000_000);
        let choose = |ticket_code: &str| RegisterHarvestRecordRequest {
            retry: None,
            planting_id: planting.id(),
            harvested_on: "2026-03-10".parse().unwrap(),
            net_grams: 1_000,
            final_grams: 900,
            destination_id: None,
            ticket_code: Some(ticket_code.to_string()),
            ticket: Some(TicketChoice {
                grain_merchant_id: open.company_id,
                id,
            }),
            notes: None,
            weight_confirmed: false,
            ticket_code_confirmed: true,
        };
        let register = RegisterHarvestRecordUseCase::new(world.harvest_record_deps());
        let saved = register.handle(&world.owner(), choose("4521")).await;
        let saved = saved.unwrap().data.record.id();
        for merchant in [&open, &closed] {
            world.tickets.change_document(merchant);
        }

        let found = ListMerchantTicketsUseCase::new(world.harvest_record_deps())
            .handle(&world.owner(), march())
            .await
            .unwrap()
            .data;
        let chosen_now = register.handle(&world.owner(), choose("4522")).await;
        let kept = GetHarvestRecordUseCase::new(world.harvest_record_deps())
            .handle(&world.owner(), GetHarvestRecordRequest { id: saved })
            .await
            .unwrap()
            .data
            .ticket
            .unwrap();

        let access: Vec<MerchantAccess> = found.iter().map(|merchant| merchant.access).collect();
        assert_eq!(
            access,
            [MerchantAccess::DocumentMismatch, MerchantAccess::Forbidden]
        );
        assert!(found[0].tickets.is_empty());
        assert!(matches!(
            chosen_now.err(),
            Some(UseCaseError::NotFound("ticket"))
        ));
        assert_eq!(kept.grain_merchant_name.as_deref(), Some("Cerealista A"));
        assert_eq!(kept.state, None);
    }

    #[tokio::test]
    async fn says_what_each_colheita_already_took_only_to_who_reads_the_colheitas() {
        let world = World::new();
        let planting = world.planting(&world.field(None, "Talhão A", 10_000), &world.soybean());
        let merchant = world.tickets.link(world.company_id, "Cerealista A", true);
        let at = "2026-03-10T12:00:00Z";
        let id = world.tickets.ticket(&merchant, "4521", at, 30_000_000);
        let register = RegisterHarvestRecordUseCase::new(world.harvest_record_deps());
        for (net_grams, final_grams) in [(10_000_000, 9_000_000), (5_000_000, 4_000_000)] {
            let request = RegisterHarvestRecordRequest {
                retry: None,
                planting_id: planting.id(),
                harvested_on: "2026-03-10".parse().unwrap(),
                net_grams,
                final_grams,
                destination_id: None,
                ticket_code: Some("4521".to_string()),
                ticket: Some(TicketChoice {
                    grain_merchant_id: merchant.company_id,
                    id,
                }),
                notes: None,
                weight_confirmed: false,
                ticket_code_confirmed: true,
            };
            register.handle(&world.owner(), request).await.unwrap();
        }
        let usecase = ListMerchantTicketsUseCase::new(world.harvest_record_deps());
        let offered = async |actor: Actor| {
            let mut found = usecase.handle(&actor, march()).await.unwrap().data;
            found.remove(0).tickets.remove(0)
        };

        let read = offered(world.owner()).await;
        let blind = offered(world.member(&["field_harvest:create"])).await;

        let weights: Vec<(i64, i64)> = read
            .uses
            .iter()
            .map(|details| (details.record.net_grams(), details.record.final_grams()))
            .collect();
        assert!(read.used);
        assert_eq!(weights, [(10_000_000, 9_000_000), (5_000_000, 4_000_000)]);
        assert_eq!(read.uses[0].field_name.as_deref(), Some("Talhão A"));
        assert!(blind.used);
        assert!(blind.uses.is_empty());
    }

    #[tokio::test]
    async fn says_when_the_period_has_more_than_100_tickets() {
        let world = World::new();
        let merchant = world.tickets.link(world.company_id, "Cerealista A", true);
        for _ in 0..=MAX_TICKETS {
            world
                .tickets
                .ticket(&merchant, "1", "2026-03-10T12:00:00Z", 30_000_000);
        }
        let usecase = ListMerchantTicketsUseCase::new(world.harvest_record_deps());

        let found = usecase.handle(&world.owner(), march()).await.unwrap().data;

        assert_eq!(found[0].tickets.len(), usize::from(MAX_TICKETS));
        assert!(found[0].more);
    }

    #[tokio::test]
    async fn refuses_a_key_the_assistant_an_inverted_period_and_who_writes_no_colheita() {
        let world = World::new();
        let usecase = ListMerchantTicketsUseCase::new(world.harvest_record_deps());
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            world.company_id,
            ["field_harvest:create".to_string()].into(),
        );
        let assistant = world.owner().with_assistant_connection(Uuid::now_v7());

        for actor in [key, assistant] {
            assert!(matches!(
                usecase.handle(&actor, march()).await.err(),
                Some(UseCaseError::Forbidden("ticket:read"))
            ));
        }
        assert!(matches!(
            usecase
                .handle(&world.member(&["field_harvest:read"]), march())
                .await
                .err(),
            Some(UseCaseError::Forbidden("field_harvest:create"))
        ));
        let inverted = ListMerchantTicketsRequest {
            weighed_to: "2026-02-28".parse().unwrap(),
            ..march()
        };
        assert!(matches!(
            usecase.handle(&world.owner(), inverted).await.err(),
            Some(UseCaseError::Domain(DomainError::Invalid {
                field: "weighed_to",
                ..
            }))
        ));
    }
}
