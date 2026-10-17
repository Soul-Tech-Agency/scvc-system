use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, view};
use super::label_ids;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};

pub struct GetContractRequest {
    pub id: Uuid,
}

pub struct GetContractResponse {
    pub data: ContractView,
    pub labels: Labels,
}

pub struct GetContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetContractRequest,
    ) -> Result<GetContractResponse, UseCaseError> {
        actor.require("contract:read")?;

        let contract = self
            .repositories
            .contracts
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        let view = view(&self.repositories, actor.company_id(), contract).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&view.contract)),
        )
        .await?;

        Ok(GetContractResponse { data: view, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::application::usecases::quality_standard::testing::{
        seed_contract_items, soybean_standard,
    };
    use crate::enterprise::entities::contract_link::ContractLink;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    #[tokio::test]
    async fn the_sale_contract_shows_what_is_covered_and_the_margin() {
        let kit = Kit::new();
        let purchase = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::Term,
            Some(30),
            None,
        );
        let sale = kit.contract(
            ContractKind::Sale,
            10_000,
            Pricing::Fixed(6_500),
            PaymentModality::Term,
            Some(30),
            None,
        );
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(500)).unwrap();
        kit.store.seed(|state| state.links.push(link));
        let usecase = GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let sale_view = usecase
            .handle(
                &kit.member(&["contract:read"]),
                GetContractRequest { id: sale.id() },
            )
            .await
            .unwrap()
            .data;
        let purchase_view = usecase
            .handle(&kit.owner(), GetContractRequest { id: purchase.id() })
            .await
            .unwrap()
            .data;

        assert_eq!(sale_view.figures.covered, sacks(500));
        assert_eq!(sale_view.figures.uncovered, sacks(9_500));
        assert_eq!(sale_view.figures.margin_per_sack, Some(500));
        assert_eq!(sale_view.figures.margin_total, Some(250_000));
        assert_eq!(purchase_view.figures.uncovered, 0);
    }

    #[tokio::test]
    async fn contract_read_alone_shows_a_sale_contracts_items_and_a_purchase_has_none() {
        let kit = Kit::new();
        let fixed = |kind| {
            kit.contract(
                kind,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            )
        };
        let sale = fixed(ContractKind::Sale);
        let sale_without = fixed(ContractKind::Sale);
        let purchase = fixed(ContractKind::Purchase);
        let items = seed_contract_items(&kit, &sale, &soybean_standard());
        let usecase = GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let reader = kit.member(&["contract:read"]);

        let with_items = usecase
            .handle(&reader, GetContractRequest { id: sale.id() })
            .await
            .unwrap()
            .data;
        let without_items = usecase
            .handle(
                &reader,
                GetContractRequest {
                    id: sale_without.id(),
                },
            )
            .await
            .unwrap()
            .data;
        let of_purchase = usecase
            .handle(&reader, GetContractRequest { id: purchase.id() })
            .await
            .unwrap()
            .data;

        assert_eq!(with_items.quality_items, items);
        assert_eq!(with_items.quality_items.items().len(), 5);
        assert!(without_items.quality_items.is_empty());
        assert!(of_purchase.quality_items.is_empty());
    }

    #[tokio::test]
    async fn another_company_is_not_found_and_reading_needs_permission() {
        let kit = Kit::new();
        let other = Kit::new().contract(
            ContractKind::Sale,
            1,
            Pricing::Fixed(1),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), GetContractRequest { id: other.id() })
                .await,
            Err(UseCaseError::NotFound("contract"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&[]), GetContractRequest { id: other.id() })
                .await,
            Err(UseCaseError::Forbidden("contract:read"))
        ));
    }
}
