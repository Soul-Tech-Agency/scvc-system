use shared_kernel::{Actor, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{UPDATE, require_any};
use crate::application::repositories::traits::partner_contract_repository::PartnerContractFilter;
use crate::application::repositories::traits::withdrawal_repository::WithdrawalFilter;
use crate::application::usecases::{LabelIds, Labels, Ports, Repositories, invalid, load_labels};
use crate::enterprise::entities::partner_contract::PartnerContract;
use crate::enterprise::entities::withdrawal::Withdrawal;

const WITHDRAWAL_UPDATE: &str = "withdrawal:update";

pub struct LinkablePartnerContractsRequest {
    pub withdrawal_id: Option<Uuid>,
    pub ticket_id: Option<Uuid>,
}

pub struct LinkableContract {
    pub contract: PartnerContract,
    pub to_deliver: i64,
}

pub struct LinkablePartnerContractsResponse {
    pub withdrawal: Withdrawal,
    /// The open contracts of the withdrawal's producer and product; empty when it was reversed.
    pub contracts: Vec<LinkableContract>,
    pub reversed: bool,
    pub labels: Labels,
}

pub struct LinkablePartnerContractsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl LinkablePartnerContractsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: LinkablePartnerContractsRequest,
    ) -> Result<LinkablePartnerContractsResponse, UseCaseError> {
        require_any(actor, &[UPDATE, WITHDRAWAL_UPDATE])?;
        let company_id = actor.company_id();
        let withdrawal = match (request.withdrawal_id, request.ticket_id) {
            (Some(id), None) => self.repositories.withdrawals.find(company_id, id).await?,
            (None, Some(ticket_id)) => self
                .repositories
                .withdrawals
                .list(
                    company_id,
                    &WithdrawalFilter {
                        ticket_id: Some(ticket_id),
                        ..WithdrawalFilter::default()
                    },
                    &PageRequest::new(Some(1), Some(1))?,
                )
                .await?
                .items
                .into_iter()
                .next(),
            _ => {
                return Err(invalid(
                    "withdrawal_id",
                    "Informe a retirada ou o ticket, só um dos dois.",
                ));
            }
        }
        .ok_or(UseCaseError::NotFound("withdrawal"))?;

        let reversed = self
            .ports
            .stock
            .is_reversed(company_id, withdrawal.movement_id())
            .await?;
        let mut contracts = Vec::new();
        if !reversed {
            let found = self
                .repositories
                .partner_contracts
                .find_all(
                    company_id,
                    &PartnerContractFilter {
                        open: Some(true),
                        seller_id: Some(withdrawal.producer_id()),
                        product_id: Some(withdrawal.product_id()),
                        ..PartnerContractFilter::default()
                    },
                )
                .await?;
            let ids: Vec<Uuid> = found.iter().map(|contract| contract.id()).collect();
            let delivered = self
                .repositories
                .partner_contracts
                .delivered(company_id, &ids)
                .await?;
            contracts = found
                .into_iter()
                .map(|contract| {
                    let delivered = delivered.get(&contract.id()).copied().unwrap_or(0);
                    LinkableContract {
                        to_deliver: (contract.quantity() - delivered).max(0),
                        contract,
                    }
                })
                .collect();
            contracts.sort_by(|a, b| {
                a.contract
                    .number()
                    .as_str()
                    .cmp(b.contract.number().as_str())
                    .then(a.contract.id().cmp(&b.contract.id()))
            });
        }

        let mut ids = LabelIds {
            partners: vec![withdrawal.producer_id()],
            products: vec![withdrawal.product_id()],
            harvests: withdrawal.harvest_id().into_iter().collect(),
            tickets: withdrawal.ticket_id().into_iter().collect(),
            partner_contracts: withdrawal.partner_contract_id().into_iter().collect(),
            ..LabelIds::default()
        };
        for linkable in &contracts {
            ids.partners.push(linkable.contract.buyer_id());
            ids.harvests.push(linkable.contract.harvest_id());
        }
        let labels = load_labels(&self.repositories, &self.ports, company_id, ids).await?;
        Ok(LinkablePartnerContractsResponse {
            withdrawal,
            contracts,
            reversed,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::application::usecases::partner_contract::close::{
        ClosePartnerContractRequest, ClosePartnerContractUseCase,
    };
    use crate::application::usecases::partner_contract::fixtures::{link, ready, registered};

    fn usecase(kit: &Kit) -> LinkablePartnerContractsUseCase {
        LinkablePartnerContractsUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn by_withdrawal(id: Uuid) -> LinkablePartnerContractsRequest {
        LinkablePartnerContractsRequest {
            withdrawal_id: Some(id),
            ticket_id: None,
        }
    }

    #[tokio::test]
    async fn lists_the_open_contracts_of_the_loads_producer_and_product_with_what_is_left() {
        let kit = ready();
        let (open, closed) = (registered(&kit).await, registered(&kit).await);
        ClosePartnerContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ClosePartnerContractRequest {
                    id: closed.id(),
                    version: 0,
                },
            )
            .await
            .unwrap();
        let delivered = kit.withdrawal(300, "2026-03-10T12:00:00Z");
        link(&kit, &delivered, &open);
        let withdrawal = kit.withdrawal(100, "2026-03-11T12:00:00Z");

        let answered = usecase(&kit)
            .handle(
                &kit.member(&["withdrawal:update"]),
                by_withdrawal(withdrawal.id()),
            )
            .await
            .unwrap();

        assert!(!answered.reversed);
        assert_eq!(answered.contracts.len(), 1);
        assert_eq!(answered.contracts[0].contract.id(), open.id());
        assert_eq!(answered.contracts[0].to_deliver, sacks(700));
        assert!(
            answered.labels.partner(kit.buyer).is_some(),
            "the buyer name comes from the partner directory"
        );
    }

    #[tokio::test]
    async fn a_reversed_load_has_no_contract_to_choose() {
        let kit = ready();
        registered(&kit).await;
        let withdrawal = kit.withdrawal(100, "2026-03-11T12:00:00Z");
        kit.stock.reverse(kit.company_id, withdrawal.movement_id());

        let answered = usecase(&kit)
            .handle(&kit.owner(), by_withdrawal(withdrawal.id()))
            .await
            .unwrap();

        assert!(answered.reversed);
        assert!(answered.contracts.is_empty());
    }

    #[tokio::test]
    async fn needs_exactly_one_of_the_two_ids_and_a_link_permission() {
        let kit = ready();
        let withdrawal = kit.withdrawal(100, "2026-03-11T12:00:00Z");

        let neither = usecase(&kit)
            .handle(
                &kit.owner(),
                LinkablePartnerContractsRequest {
                    withdrawal_id: None,
                    ticket_id: None,
                },
            )
            .await;
        let both = usecase(&kit)
            .handle(
                &kit.owner(),
                LinkablePartnerContractsRequest {
                    withdrawal_id: Some(withdrawal.id()),
                    ticket_id: Some(Uuid::now_v7()),
                },
            )
            .await;
        let reader = usecase(&kit)
            .handle(
                &kit.member(&["partner_contract:read", "withdrawal:read"]),
                by_withdrawal(withdrawal.id()),
            )
            .await;
        let unknown_ticket = usecase(&kit)
            .handle(
                &kit.owner(),
                LinkablePartnerContractsRequest {
                    withdrawal_id: None,
                    ticket_id: Some(Uuid::now_v7()),
                },
            )
            .await;

        assert!(matches!(neither.err().unwrap(), UseCaseError::Domain(_)));
        assert!(matches!(both.err().unwrap(), UseCaseError::Domain(_)));
        assert!(matches!(reader.err().unwrap(), UseCaseError::Forbidden(_)));
        assert!(matches!(
            unknown_ticket.err().unwrap(),
            UseCaseError::NotFound("withdrawal")
        ));
    }
}
