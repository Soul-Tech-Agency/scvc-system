use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PartnerContractView, READ, find_contract, require_member, view_one};
use crate::application::usecases::{Labels, Ports, Repositories};

pub struct GetPartnerContractRequest {
    pub id: Uuid,
}

pub struct GetPartnerContractResponse {
    pub data: PartnerContractView,
    pub labels: Labels,
}

pub struct GetPartnerContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetPartnerContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPartnerContractRequest,
    ) -> Result<GetPartnerContractResponse, UseCaseError> {
        require_member(actor, READ)?;

        let contract = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        let (data, labels) = view_one(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            contract,
        )
        .await?;
        Ok(GetPartnerContractResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::ticket_directory::TicketInfo;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::application::usecases::partner_contract::fixtures::{
        link, ready, registered, shareholders, withdrawal_with_ticket,
    };
    use crate::enterprise::value_objects::ticket_direction::TicketDirection;

    fn usecase(kit: &Kit) -> GetPartnerContractUseCase {
        GetPartnerContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    #[tokio::test]
    async fn shows_delivered_to_deliver_over_delivered_and_the_loads_with_their_tickets() {
        let kit = ready();
        let contract = registered(&kit).await;
        let first = kit.withdrawal(600, "2026-03-10T12:00:00Z");
        let second = kit.withdrawal(500, "2026-03-12T12:00:00Z");
        let unlinked = kit.withdrawal(70, "2026-03-13T12:00:00Z");
        link(&kit, &first, &contract);
        link(&kit, &second, &contract);
        let _ = unlinked;

        let response = usecase(&kit)
            .handle(
                &kit.member(&["partner_contract:read"]),
                GetPartnerContractRequest { id: contract.id() },
            )
            .await
            .unwrap();

        let view = &response.data;
        assert_eq!(view.delivered, sacks(1_100));
        assert_eq!(view.to_deliver(), 0);
        assert_eq!(view.over_delivered(), sacks(100));
        assert!(view.seller_is_shareholder);
        let loads = view.loads.as_ref().unwrap();
        assert_eq!(
            loads
                .iter()
                .map(|load| load.withdrawal_id)
                .collect::<Vec<_>>(),
            [first.id(), second.id()]
        );
        assert_eq!(
            response.labels.harvest(kit.harvest.id),
            Some("Soja 2025/26")
        );
    }

    #[tokio::test]
    async fn a_load_with_a_ticket_carries_its_scale_code() {
        let kit = ready();
        let contract = registered(&kit).await;
        let ticket_id = uuid::Uuid::now_v7();
        kit.tickets.set(
            kit.company_id,
            TicketInfo {
                id: ticket_id,
                scale_code: "T-0042".to_string(),
                direction: TicketDirection::Outbound,
                net_weight_kg: 30_000,
                carrier_id: None,
                second_weighing_at: chrono::Utc::now(),
            },
        );
        let withdrawal = withdrawal_with_ticket(&kit, ticket_id, 500);
        link(&kit, &withdrawal, &contract);

        let response = usecase(&kit)
            .handle(
                &kit.owner(),
                GetPartnerContractRequest { id: contract.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.labels.ticket(ticket_id), Some("T-0042"));
    }

    #[tokio::test]
    async fn a_seller_taken_off_the_shareholders_still_shows_marked_as_former() {
        let kit = ready();
        let contract = registered(&kit).await;
        shareholders(&kit, &[]);

        let view = usecase(&kit)
            .handle(
                &kit.owner(),
                GetPartnerContractRequest { id: contract.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(!view.seller_is_shareholder);
    }

    #[tokio::test]
    async fn contract_read_does_not_open_a_partner_contract_and_other_companies_are_not_found() {
        let kit = ready();
        let other = ready();
        let contract = registered(&kit).await;
        let usecase = usecase(&kit);

        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&[
                        "contract:read",
                        "withdrawal:update",
                        "partner_contract:update"
                    ]),
                    GetPartnerContractRequest { id: contract.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("partner_contract:read"))
        ));
        assert!(matches!(
            GetPartnerContractUseCase::new(other.repositories.clone(), other.ports.clone())
                .handle(
                    &other.owner(),
                    GetPartnerContractRequest { id: contract.id() }
                )
                .await,
            Err(UseCaseError::NotFound("partner_contract"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner().with_assistant_connection(Uuid::now_v7()),
                    GetPartnerContractRequest { id: contract.id() }
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
