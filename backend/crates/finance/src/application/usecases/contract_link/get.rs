use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ContractLinkView, label_ids, link_views};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};

pub struct GetContractLinkRequest {
    pub id: Uuid,
}

pub struct GetContractLinkResponse {
    pub data: ContractLinkView,
    pub labels: Labels,
}

pub struct GetContractLinkUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetContractLinkUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetContractLinkRequest,
    ) -> Result<GetContractLinkResponse, UseCaseError> {
        actor.require("contract_link:read")?;

        let link = self
            .repositories
            .links
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract_link"))?;
        let views = link_views(&self.repositories, actor.company_id(), vec![link]).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(&views),
        )
        .await?;
        let data = views
            .into_iter()
            .next()
            .ok_or(UseCaseError::NotFound("contract_link"))?;

        Ok(GetContractLinkResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::enterprise::entities::contract_link::ContractLink;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    #[tokio::test]
    async fn gets_a_link_with_both_contracts() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            100,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let purchase = kit.contract(
            ContractKind::Purchase,
            100,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(50)).unwrap();
        kit.store.seed(|state| state.links.push(link.clone()));
        let usecase = GetContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let response = usecase
            .handle(
                &kit.member(&["contract_link:read"]),
                GetContractLinkRequest { id: link.id() },
            )
            .await
            .unwrap();
        assert_eq!(response.data.sale.contract, sale);
        assert_eq!(response.data.purchase.figures.effective_price, None);
        assert_eq!(response.labels.partner(kit.producer), Some("João da Silva"));

        let other = Kit::new();
        assert!(matches!(
            GetContractLinkUseCase::new(other.repositories.clone(), other.ports.clone())
                .handle(&other.owner(), GetContractLinkRequest { id: link.id() })
                .await,
            Err(UseCaseError::NotFound("contract_link"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&[]), GetContractLinkRequest { id: link.id() })
                .await,
            Err(UseCaseError::Forbidden("contract_link:read"))
        ));
    }
}
