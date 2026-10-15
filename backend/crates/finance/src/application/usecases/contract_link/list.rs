use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{ContractLinkView, label_ids, link_views};
use crate::application::repositories::traits::contract_link_repository::ContractLinkFilter;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page};

pub struct ListContractLinksRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub sale_contract_id: Option<Uuid>,
    pub purchase_contract_id: Option<Uuid>,
}

pub struct ListContractLinksResponse {
    pub data: Vec<ContractLinkView>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListContractLinksUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListContractLinksUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListContractLinksRequest,
    ) -> Result<ListContractLinksResponse, UseCaseError> {
        actor.require("contract_link:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = ContractLinkFilter {
            sale_contract_id: request.sale_contract_id,
            purchase_contract_id: request.purchase_contract_id,
        };

        let links = self
            .repositories
            .links
            .list(actor.company_id(), &filter, &page)
            .await?;
        let views = link_views(&self.repositories, actor.company_id(), links.items).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(&views),
        )
        .await?;

        Ok(ListContractLinksResponse {
            meta: PageMeta::new(&page, links.total),
            data: views,
            labels,
        })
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
    async fn lists_the_links_of_a_sale_contract() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let other_sale = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let purchase = kit.contract(
            ContractKind::Purchase,
            1_000,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(100)).unwrap();
        let other =
            ContractLink::new(kit.company_id, other_sale.id(), purchase.id(), sacks(100)).unwrap();
        kit.store
            .seed(|state| state.links.extend([link.clone(), other]));

        let response = ListContractLinksUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["contract_link:read"]),
                ListContractLinksRequest {
                    page: None,
                    per_page: None,
                    sale_contract_id: Some(sale.id()),
                    purchase_contract_id: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(response.meta.total, 1);
        assert_eq!(response.data[0].link, link);
        assert_eq!(response.data[0].purchase.figures.covered, sacks(200));
    }

    #[tokio::test]
    async fn requires_contract_link_read() {
        let kit = Kit::new();

        assert!(matches!(
            ListContractLinksUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&[]),
                    ListContractLinksRequest {
                        page: None,
                        per_page: None,
                        sale_contract_id: None,
                        purchase_contract_id: None,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("contract_link:read"))
        ));
    }
}
