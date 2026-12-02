use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::tickets::Refusal;
use super::{UPDATE, explain, find_contract};
use crate::application::repositories::traits::service_contract_repository::{
    LINKS_CHANGED, ServiceContractTouch,
};
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::Repositories;
use crate::application::usecases::service_contract::named;
use crate::application::usecases::shortfall_charge::{WaiverDelta, level_contracts};
use crate::enterprise::entities::service_ticket_link::ServiceTicketLink;
use crate::enterprise::entities::waiver_shortfall_charge::{
    WaiverChange, WaiverContract, WaiverShortfallCharge,
};
use crate::enterprise::value_objects::waiver_shortfall::ShortfallOrigin;

pub struct RemoveServiceTicketLinkRequest {
    pub service_contract_id: Uuid,
    pub ticket_id: Uuid,
}

#[cfg_attr(not(test), allow(dead_code))]
pub struct RemoveServiceTicketLinkResponse {
    pub data: ServiceTicketLink,
    pub shortfall_charge: Option<WaiverShortfallCharge>,
}

pub struct RemoveServiceTicketLinkUseCase {
    repositories: Repositories,
}

fn billed() -> UseCaseError {
    UseCaseError::Domain(shared_kernel::DomainError::Rule {
        code: Refusal::Billed.code(),
        message: Refusal::Billed.message().to_string(),
    })
}

impl RemoveServiceTicketLinkUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveServiceTicketLinkRequest,
    ) -> Result<RemoveServiceTicketLinkResponse, UseCaseError> {
        actor.require(UPDATE)?;
        let company_id = actor.company_id();
        let contract =
            find_contract(&self.repositories, company_id, request.service_contract_id).await?;
        let link = self
            .repositories
            .service_contracts
            .links_of_tickets(company_id, &[request.ticket_id])
            .await?
            .into_iter()
            .find(|link| link.service_contract_id() == contract.id())
            .ok_or(UseCaseError::NotFound("service_ticket_link"))?;
        if link.is_billed() {
            return Err(billed());
        }
        let mut changes = Changes::audited(
            ActionPerformed::new(
                actor,
                "finance.service_ticket_link.remove",
                "service_contract",
                contract.id(),
            )
            .before(
                json!({ "service_contract_id": contract.id(), "ticket_ids": [link.ticket_id()] }),
            )
            .after(
                json!({ "service_contract_id": contract.id(), "ticket_ids": [link.ticket_id()] }),
            )
            .subject_ids([contract.partner_id()]),
        );
        changes.service.touched.push(ServiceContractTouch {
            id: contract.id(),
            company_id,
            version: contract.version(),
            open_only: false,
        });
        changes.service.unlinked.push(link.clone());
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
                measured: -link.measured_grams(),
                waived: 0,
            }],
            WaiverChange::Fell {
                origin: ShortfallOrigin::TicketUnlinked,
                ticket_id: link.ticket_id(),
            },
            &mut changes,
        )
        .await?;
        match self.repositories.unit_of_work.commit(changes).await {
            Ok(_) => Ok(RemoveServiceTicketLinkResponse {
                data: link,
                shortfall_charge: leveled.created.into_iter().next(),
            }),
            Err(error) if named(&error, LINKS_CHANGED) => {
                let now = self
                    .repositories
                    .service_contracts
                    .links_of_tickets(company_id, &[request.ticket_id])
                    .await?
                    .into_iter()
                    .find(|stored| stored.service_contract_id() == contract.id());
                match now {
                    Some(stored) if stored.is_billed() => Err(billed()),
                    Some(_) => Err(error.into()),
                    None => Err(UseCaseError::NotFound("service_ticket_link")),
                }
            }
            Err(error) => {
                Err(explain(&self.repositories, company_id, contract.id(), false, error).await)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::service_contract::fixtures::{
        code_of, linked, registered, stored, ticket,
    };
    use crate::application::usecases::service_statement::fixtures::confirmed;

    fn usecase(kit: &Kit) -> RemoveServiceTicketLinkUseCase {
        RemoveServiceTicketLinkUseCase::new(kit.repositories.clone())
    }

    #[tokio::test]
    async fn unlinks_an_unbilled_ticket_also_on_a_closed_contract_and_audits() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let free = ticket(&kit);
        linked(&kit, &contract, &free);
        kit.store.seed(|state| state.service_contracts[0].close());

        usecase(&kit)
            .handle(
                &kit.member(&["service_contract:update"]),
                RemoveServiceTicketLinkRequest {
                    service_contract_id: contract.id(),
                    ticket_id: free.id,
                },
            )
            .await
            .unwrap();

        assert!(kit.store.state().service_links.is_empty());
        assert_eq!(
            stored(&kit, contract.id()).version(),
            contract.version() + 1
        );
        assert_eq!(
            kit.store.actions().pop().unwrap().action,
            "finance.service_ticket_link.remove"
        );
    }

    #[tokio::test]
    async fn a_billed_ticket_is_422_and_a_ticket_not_linked_here_is_404() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let other_contract = registered(&kit).await;
        let billed_ticket = ticket(&kit);
        linked(&kit, &contract, &billed_ticket);
        confirmed(&kit, &contract, &[billed_ticket.id]).await;
        let elsewhere = ticket(&kit);
        linked(&kit, &other_contract, &elsewhere);
        let usecase = usecase(&kit);

        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        RemoveServiceTicketLinkRequest {
                            service_contract_id: contract.id(),
                            ticket_id: billed_ticket.id,
                        }
                    )
                    .await
            ),
            "ticket_billed"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        RemoveServiceTicketLinkRequest {
                            service_contract_id: contract.id(),
                            ticket_id: elsewhere.id,
                        }
                    )
                    .await
            ),
            "not_found:service_ticket_link"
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
                        &kit.member(&["service_contract:read"]),
                        RemoveServiceTicketLinkRequest {
                            service_contract_id: contract.id(),
                            ticket_id: Uuid::now_v7(),
                        }
                    )
                    .await
            ),
            "forbidden:service_contract:update"
        );
    }

    #[tokio::test]
    async fn an_unlink_below_the_waived_charges_the_difference_and_a_second_only_the_new_part() {
        use crate::application::usecases::fixtures::sacks;
        use crate::application::usecases::shortfall_charge::tests::waived;
        use crate::enterprise::value_objects::waiver_shortfall::{
            ShortfallChargeStatus, ShortfallOrigin,
        };

        let kit = Kit::new();
        let contract = registered(&kit).await;
        let (first, second) = (ticket(&kit), ticket(&kit));
        linked(&kit, &contract, &first);
        linked(&kit, &contract, &second);
        waived(&kit, contract.id(), sacks(510));
        let member = kit.member(&["service_contract:update"]);

        let charge = usecase(&kit)
            .handle(
                &member,
                RemoveServiceTicketLinkRequest {
                    service_contract_id: contract.id(),
                    ticket_id: first.id,
                },
            )
            .await
            .unwrap()
            .shortfall_charge
            .unwrap();
        let again = usecase(&kit)
            .handle(
                &member,
                RemoveServiceTicketLinkRequest {
                    service_contract_id: contract.id(),
                    ticket_id: second.id,
                },
            )
            .await
            .unwrap()
            .shortfall_charge
            .unwrap();

        assert_eq!(charge.quantity(), sacks(20));
        assert_eq!(charge.origin(), ShortfallOrigin::TicketUnlinked);
        assert_eq!(charge.ticket_id(), first.id);
        assert_eq!(charge.status(), ShortfallChargeStatus::Pending);
        assert_eq!(charge.created_by(), member.user_id());
        assert_eq!(charge.fee_per_sack(), None);
        assert_eq!(again.quantity(), sacks(490));
        assert_eq!(kit.store.state().shortfall_charges.len(), 2);
        assert!(kit.store.actions().iter().any(|action| action.action
            == "finance.waiver_shortfall_charge.register"
            && action.subject_ids == [kit.producer]));
    }

    #[tokio::test]
    async fn an_unlink_inside_the_remaining_charges_nothing() {
        use crate::application::usecases::fixtures::sacks;
        use crate::application::usecases::shortfall_charge::tests::waived;

        let kit = Kit::new();
        let contract = registered(&kit).await;
        let (first, second) = (ticket(&kit), ticket(&kit));
        linked(&kit, &contract, &first);
        linked(&kit, &contract, &second);
        waived(&kit, contract.id(), sacks(490));

        let response = usecase(&kit)
            .handle(
                &kit.owner(),
                RemoveServiceTicketLinkRequest {
                    service_contract_id: contract.id(),
                    ticket_id: first.id,
                },
            )
            .await
            .unwrap();

        assert!(response.shortfall_charge.is_none());
        assert!(kit.store.state().shortfall_charges.is_empty());
    }
}
