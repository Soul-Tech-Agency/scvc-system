use shared_kernel::{Actor, DomainError, PageMeta, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, views};
use super::label_ids;
use crate::application::repositories::traits::contract_repository::ContractFilter;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page, parse};

pub struct ListContractsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub kind: Option<String>,
    pub partner_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub payment_modality: Option<String>,
    pub status: Option<String>,
}

pub struct ListContractsResponse {
    pub data: Vec<ContractView>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListContractsUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn open_filter(status: Option<&str>) -> Result<Option<bool>, DomainError> {
    match status.filter(|status| !status.is_empty()) {
        None => Ok(None),
        Some("open") => Ok(Some(true)),
        Some("closed") => Ok(Some(false)),
        Some(_) => Err(DomainError::Invalid {
            field: "status",
            message: "Situação inválida: use open ou closed.".to_string(),
        }),
    }
}

impl ListContractsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListContractsRequest,
    ) -> Result<ListContractsResponse, UseCaseError> {
        actor.require("contract:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = ContractFilter {
            kind: parse(request.kind.as_deref())?,
            partner_id: request.partner_id,
            product_id: request.product_id,
            harvest_id: request.harvest_id,
            payment_modality: parse(request.payment_modality.as_deref())?,
            open: open_filter(request.status.as_deref())?,
        };

        let contracts = self
            .repositories
            .contracts
            .list(actor.company_id(), &filter, &page)
            .await?;
        let views = views(&self.repositories, actor.company_id(), contracts.items).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(views.iter().map(|view| &view.contract)),
        )
        .await?;

        Ok(ListContractsResponse {
            meta: PageMeta::new(&page, contracts.total),
            data: views,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    fn request() -> ListContractsRequest {
        ListContractsRequest {
            page: None,
            per_page: None,
            kind: None,
            partner_id: None,
            product_id: None,
            harvest_id: None,
            payment_modality: None,
            status: None,
        }
    }

    #[tokio::test]
    async fn filters_by_kind_modality_and_open_or_closed() {
        let kit = Kit::new();
        let purchase = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let mut closed = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        closed.close();
        kit.store.seed(|state| state.contracts[1] = closed.clone());
        let usecase = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let purchases = usecase
            .handle(
                &kit.member(&["contract:read"]),
                ListContractsRequest {
                    kind: Some("purchase".to_string()),
                    payment_modality: Some("on_fixation".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();
        let closed_ones = usecase
            .handle(
                &kit.owner(),
                ListContractsRequest {
                    status: Some("closed".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(purchases.data.len(), 1);
        assert_eq!(purchases.data[0].contract.id(), purchase.id());
        assert_eq!(closed_ones.data.len(), 1);
        assert_eq!(closed_ones.data[0].contract.id(), closed.id());
    }

    #[tokio::test]
    async fn rejects_an_unknown_status_and_needs_permission() {
        let kit = Kit::new();
        let usecase = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    ListContractsRequest {
                        status: Some("archived".to_string()),
                        ..request()
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "status",
                ..
            }))
        ));
        assert!(matches!(
            usecase.handle(&kit.member(&[]), request()).await,
            Err(UseCaseError::Forbidden("contract:read"))
        ));
    }
}
