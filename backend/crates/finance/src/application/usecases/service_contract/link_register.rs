use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::tickets::{check_count, check_link, measured_grams, unique_ids};
use super::{LinkView, UPDATE, closed, explain, find_contract, service_tickets};
use crate::application::repositories::traits::service_contract_repository::ServiceContractTouch;
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::shortfall_charge::{WaiverDelta, level_contracts};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::service_ticket_link::ServiceTicketLink;
use crate::enterprise::entities::waiver_shortfall_charge::{
    LevelingSubject, ShortfallReduction, WaiverChange, WaiverContract,
};
use crate::enterprise::value_objects::waiver_shortfall::LevelingCause;

pub struct RegisterServiceTicketLinksRequest {
    pub service_contract_id: Uuid,
    pub ticket_ids: Vec<Uuid>,
}

pub struct RegisterServiceTicketLinksResponse {
    pub data: Vec<LinkView>,
    pub canceled_shortfall_charge_ids: Vec<Uuid>,
    pub reduced_shortfall_charges: Vec<ShortfallReduction>,
}

pub struct RegisterServiceTicketLinksUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RegisterServiceTicketLinksUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterServiceTicketLinksRequest,
    ) -> Result<RegisterServiceTicketLinksResponse, UseCaseError> {
        actor.require(UPDATE)?;
        check_count(&request.ticket_ids)?;
        let ids = unique_ids(&request.ticket_ids);
        let company_id = actor.company_id();
        let contract =
            find_contract(&self.repositories, company_id, request.service_contract_id).await?;
        if !contract.is_open() {
            return Err(closed());
        }
        let tickets = service_tickets(&self.ports, company_id, &ids).await?;
        let linked = self
            .repositories
            .service_contracts
            .links_of_tickets(company_id, &ids)
            .await?;
        for (index, id) in request.ticket_ids.iter().enumerate() {
            if request.ticket_ids[..index].contains(id) {
                continue;
            }
            let already = linked.iter().any(|link| link.ticket_id() == *id);
            check_link(&contract, tickets.get(id), already)
                .map_err(|refusal| refusal.error(index))?;
        }
        let links: Vec<ServiceTicketLink> = ids
            .iter()
            .filter_map(|id| {
                let ticket = tickets.get(id)?;
                let grams = measured_grams(ticket)?;
                Some(
                    ServiceTicketLink::new(company_id, contract.id(), *id, grams)
                        .with_entry(ticket.stock_movement_id),
                )
            })
            .collect();
        let mut changes = Changes::audited(
            ActionPerformed::new(
                actor,
                "finance.service_ticket_link.register",
                "service_contract",
                contract.id(),
            )
            .after(json!({
                "service_contract_id": contract.id(),
                "ticket_ids": ids,
                "links": links
                    .iter()
                    .map(|link| json!({
                        "ticket_id": link.ticket_id(),
                        "measured_grams": link.measured_grams(),
                    }))
                    .collect::<Vec<_>>(),
            }))
            .subject_ids([contract.partner_id()]),
        );
        changes.service.touched.push(ServiceContractTouch {
            id: contract.id(),
            company_id,
            version: contract.version(),
            open_only: true,
        });
        changes.service.links = links.clone();
        let leveled = level_contracts(
            &self.repositories,
            actor,
            &[WaiverDelta {
                contract: WaiverContract {
                    company_id,
                    service_contract_id: contract.id(),
                    partner_id: contract.partner_id(),
                    product_id: contract.product_id(),
                },
                measured: links.iter().map(ServiceTicketLink::measured_grams).sum(),
                waived: 0,
            }],
            WaiverChange::Rose(LevelingSubject {
                cause: LevelingCause::TicketLinked,
                ticket_id: links.first().map(ServiceTicketLink::ticket_id),
                withdrawal_id: None,
                movement_id: None,
            }),
            &mut changes,
        )
        .await?;
        if let Err(error) = self.repositories.unit_of_work.commit(changes).await {
            return Err(explain(&self.repositories, company_id, contract.id(), true, error).await);
        }
        Ok(RegisterServiceTicketLinksResponse {
            data: links
                .into_iter()
                .map(|link| LinkView {
                    ticket: tickets.get(&link.ticket_id()).cloned(),
                    changed_after_billing: false,
                    link,
                })
                .collect(),
            canceled_shortfall_charge_ids: leveled.canceled,
            reduced_shortfall_charges: leveled.reduced,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::ticket_directory::TicketStockStatus;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::service_contract::fixtures::{
        code_of, linked, registered, stored, ticket,
    };
    use crate::enterprise::value_objects::ticket_direction::TicketDirection;

    fn usecase(kit: &Kit) -> RegisterServiceTicketLinksUseCase {
        RegisterServiceTicketLinksUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn request(contract_id: Uuid, ticket_ids: Vec<Uuid>) -> RegisterServiceTicketLinksRequest {
        RegisterServiceTicketLinksRequest {
            service_contract_id: contract_id,
            ticket_ids,
        }
    }

    #[tokio::test]
    async fn links_the_clients_posted_inbound_tickets_all_at_once_bumping_the_version() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let (first, second) = (ticket(&kit), ticket(&kit));

        let response = usecase(&kit)
            .handle(
                &kit.member(&["service_contract:update"]),
                request(contract.id(), vec![first.id, second.id, first.id]),
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 2);
        let links = kit.store.state().service_links.clone();
        assert_eq!(links.len(), 2);
        let first_link = links
            .iter()
            .find(|link| link.ticket_id() == first.id)
            .unwrap();
        assert_eq!(first_link.entry_movement_id(), first.stock_movement_id);
        assert!(first_link.entry_movement_id().is_some());
        assert_eq!(
            stored(&kit, contract.id()).version(),
            contract.version() + 1
        );
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(action.action, "finance.service_ticket_link.register");
        assert_eq!(action.entity, "service_contract");
        assert_eq!(action.entity_id, contract.id());
        assert_eq!(action.subject_ids, [kit.producer]);
        assert_eq!(
            action.after.unwrap()["ticket_ids"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[tokio::test]
    async fn the_first_refused_ticket_answers_and_nothing_is_linked() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let good = ticket(&kit);
        let mut outbound = ticket(&kit);
        outbound.direction = TicketDirection::Outbound;
        kit.tickets.set_service(kit.company_id, outbound.clone());
        let mut third_party = ticket(&kit);
        third_party.third_party = true;
        kit.tickets.set_service(kit.company_id, third_party.clone());
        let mut pending = ticket(&kit);
        pending.stock_status = TicketStockStatus::Other;
        kit.tickets.set_service(kit.company_id, pending.clone());
        let mut someone_else = ticket(&kit);
        someone_else.owner_id = Some(kit.buyer);
        kit.tickets
            .set_service(kit.company_id, someone_else.clone());
        let mut corn = ticket(&kit);
        corn.product_id = Some(kit.corn.id);
        kit.tickets.set_service(kit.company_id, corn.clone());
        let usecase = usecase(&kit);

        for refused in [&outbound, &third_party, &pending, &someone_else, &corn] {
            assert_eq!(
                code_of(
                    usecase
                        .handle(
                            &kit.owner(),
                            request(contract.id(), vec![good.id, refused.id])
                        )
                        .await
                ),
                "ticket_not_linkable@1"
            );
        }
        assert!(kit.store.state().service_links.is_empty());
    }

    #[tokio::test]
    async fn another_companys_a_removed_and_a_nonexistent_ticket_answer_the_same() {
        let kit = Kit::new();
        let other = Kit::new();
        let contract = registered(&kit).await;
        let foreign = ticket(&other);
        let foreign_contract = registered(&other).await;
        let foreign_linked = ticket(&other);
        linked(&other, &foreign_contract, &foreign_linked);
        let removed = ticket(&kit);
        kit.tickets.forget_service(removed.id);
        let usecase = usecase(&kit);

        for id in [foreign.id, foreign_linked.id, removed.id, Uuid::now_v7()] {
            let error = usecase
                .handle(&kit.owner(), request(contract.id(), vec![id]))
                .await
                .err()
                .unwrap();
            assert_eq!(
                format!("{error:?}"),
                format!(
                    "{:?}",
                    crate::application::usecases::service_contract::tickets::Refusal::NotLinkable
                        .error(0)
                )
            );
        }
    }

    #[tokio::test]
    async fn a_ticket_already_linked_to_any_contract_is_refused() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let other_contract = registered(&kit).await;
        let taken = ticket(&kit);
        linked(&kit, &other_contract, &taken);

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(&kit.owner(), request(contract.id(), vec![taken.id]))
                    .await
            ),
            "ticket_already_linked@0"
        );
    }

    #[tokio::test]
    async fn a_closed_contract_takes_no_link_and_the_bounds_hold() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let usecase = usecase(&kit);

        assert_eq!(
            code_of(
                usecase
                    .handle(&kit.owner(), request(contract.id(), Vec::new()))
                    .await
            ),
            "invalid:ticket_ids"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        request(contract.id(), vec![Uuid::now_v7(); 501])
                    )
                    .await
            ),
            "invalid:ticket_ids"
        );
        kit.store.seed(|state| state.service_contracts[0].close());
        assert_eq!(
            code_of(
                usecase
                    .handle(&kit.owner(), request(contract.id(), vec![ticket(&kit).id]))
                    .await
            ),
            "service_contract_closed"
        );
    }

    #[tokio::test]
    async fn needs_service_contract_update() {
        let kit = Kit::new();
        let contract = registered(&kit).await;

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.member(&["service_contract:read", "contract_link:create"]),
                        request(contract.id(), vec![ticket(&kit).id])
                    )
                    .await
            ),
            "forbidden:service_contract:update"
        );
    }

    #[tokio::test]
    async fn a_new_link_cancels_pending_charges_newest_first_and_reduces_the_last_reached() {
        use crate::application::usecases::fixtures::sacks;
        use crate::application::usecases::shortfall_charge::tests::{charges, pending_on, waived};
        use crate::enterprise::value_objects::waiver_shortfall::ShortfallChargeStatus;

        let kit = Kit::new();
        let contract = registered(&kit).await;
        waived(&kit, contract.id(), sacks(40));
        let older = pending_on(&kit, contract.id(), sacks(10), None);
        let newer = pending_on(&kit, contract.id(), sacks(30), None);
        let mut small = ticket(&kit);
        small.final_weight_grams = Some(sacks(35));
        kit.tickets.set_service(kit.company_id, small.clone());

        let response = usecase(&kit)
            .handle(&kit.owner(), request(contract.id(), vec![small.id]))
            .await
            .unwrap();

        assert_eq!(response.canceled_shortfall_charge_ids, [newer.id()]);
        let reduction = &response.reduced_shortfall_charges[0];
        assert_eq!(reduction.charge_id, older.id());
        assert_eq!(
            (reduction.quantity_before, reduction.quantity_after),
            (sacks(10), sacks(5))
        );
        assert_eq!(reduction.ticket_id, Some(small.id));
        assert_eq!(
            charges(&kit),
            [
                (sacks(5), ShortfallChargeStatus::Pending),
                (sacks(30), ShortfallChargeStatus::Canceled)
            ]
        );
        let state = kit.store.state();
        assert_eq!(state.shortfall_reductions.len(), 1);
        assert_eq!(state.shortfall_charges[0].version(), older.version() + 1);
        assert_eq!(state.shortfall_charges[0].original_quantity(), sacks(10));
        assert_eq!(
            state.shortfall_charges[1].reason(),
            Some("Novo ticket vinculado ao contrato")
        );
    }

    #[tokio::test]
    async fn a_link_without_pending_charges_answers_empty_lists() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let free = ticket(&kit);

        let response = usecase(&kit)
            .handle(&kit.owner(), request(contract.id(), vec![free.id]))
            .await
            .unwrap();

        assert!(response.canceled_shortfall_charge_ids.is_empty());
        assert!(response.reduced_shortfall_charges.is_empty());
    }
}
