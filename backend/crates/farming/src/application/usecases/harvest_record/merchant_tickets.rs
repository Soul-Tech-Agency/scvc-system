use std::collections::HashSet;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{HarvestRecordDeps, TICKET_READ, person};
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedTicket {
    pub ticket: MerchantTicket,
    /// Already chosen in a colheita of the farm not removed.
    pub used: bool,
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
            } else if self.deps.reads_tickets(actor, &merchant).await? {
                MerchantAccess::Ok
            } else {
                MerchantAccess::Forbidden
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
            let used: HashSet<Uuid> = self
                .deps
                .harvest_records
                .linked_tickets(actor.company_id(), &ids)
                .await?
                .into_iter()
                .collect();
            data.push(MerchantTickets {
                merchant,
                access,
                tickets: found
                    .into_iter()
                    .map(|ticket| OfferedTicket {
                        used: used.contains(&ticket.id),
                        ticket,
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
