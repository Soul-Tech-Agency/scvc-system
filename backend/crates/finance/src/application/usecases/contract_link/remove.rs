use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{link_json, partner_ids};
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::Repositories;
use crate::enterprise::entities::contract_link::ContractLink;

pub struct RemoveContractLinkRequest {
    pub id: Uuid,
}

pub struct RemoveContractLinkResponse {
    pub data: ContractLink,
}

pub struct RemoveContractLinkUseCase {
    repositories: Repositories,
}

impl RemoveContractLinkUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveContractLinkRequest,
    ) -> Result<RemoveContractLinkResponse, UseCaseError> {
        actor.require("contract_link:delete")?;

        let link = self
            .repositories
            .links
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract_link"))?;
        let contracts = self
            .repositories
            .contracts
            .find_many(
                actor.company_id(),
                &[link.sale_contract_id(), link.purchase_contract_id()],
            )
            .await?;

        let action = ActionPerformed::new(
            actor,
            "finance.contract_link.remove",
            "contract_link",
            link.id(),
        )
        .before(link_json(&link))
        .subject_ids(partner_ids(&contracts));
        let mut changes = Changes::audited(action);
        changes.deleted_links.push(link.clone());
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(RemoveContractLinkResponse { data: link })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    #[tokio::test]
    async fn deletes_a_link_and_nothing_else() {
        let kit = Kit::new();
        let link =
            ContractLink::new(kit.company_id, Uuid::now_v7(), Uuid::now_v7(), sacks(1)).unwrap();
        kit.store.seed(|state| state.links.push(link.clone()));

        RemoveContractLinkUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["contract_link:delete"]),
                RemoveContractLinkRequest { id: link.id() },
            )
            .await
            .unwrap();

        let state = kit.store.state();
        assert!(state.links.is_empty());
        assert!(state.titles.is_empty() && state.events.is_empty());
    }

    #[tokio::test]
    async fn a_removal_audits_the_partners_of_both_contracts() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let purchase = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(1)).unwrap();
        kit.store.seed(|state| state.links.push(link.clone()));

        RemoveContractLinkUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), RemoveContractLinkRequest { id: link.id() })
            .await
            .unwrap();

        let mut partners = vec![kit.buyer, kit.producer];
        partners.sort();
        assert_eq!(kit.store.actions()[0].subject_ids, partners);
    }

    #[tokio::test]
    async fn requires_contract_link_delete_and_a_link_of_the_company() {
        let kit = Kit::new();
        let usecase = RemoveContractLinkUseCase::new(kit.repositories.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["contract_link:update"]),
                    RemoveContractLinkRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("contract_link:delete"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    RemoveContractLinkRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::NotFound("contract_link"))
        ));
    }
}
