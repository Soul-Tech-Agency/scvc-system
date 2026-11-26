use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{READ, ServiceContractView, views};
use crate::application::repositories::traits::service_contract_repository::ServiceContractFilter;
use crate::application::usecases::{Labels, Ports, Repositories, invalid, page};

pub struct ListServiceContractsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub partner_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub status: Option<String>,
    pub number: Option<String>,
    pub signed: Option<bool>,
}

pub struct ListServiceContractsResponse {
    pub data: Vec<ServiceContractView>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListServiceContractsUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn open_of(status: Option<&str>) -> Result<Option<bool>, UseCaseError> {
    match status.filter(|status| !status.is_empty()) {
        None => Ok(None),
        Some("open") => Ok(Some(true)),
        Some("closed") => Ok(Some(false)),
        Some(_) => Err(invalid("status", "Situação inválida.")),
    }
}

impl ListServiceContractsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListServiceContractsRequest,
    ) -> Result<ListServiceContractsResponse, UseCaseError> {
        actor.require(READ)?;
        let page = page(request.page, request.per_page)?;
        let filter = ServiceContractFilter {
            partner_id: request.partner_id,
            product_id: request.product_id,
            harvest_id: request.harvest_id,
            open: open_of(request.status.as_deref())?,
            number: request.number,
            signed: request.signed,
        };
        let found = self
            .repositories
            .service_contracts
            .list(actor.company_id(), &filter, &page)
            .await?;
        let (data, labels) = views(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            found.items,
            false,
        )
        .await?;
        Ok(ListServiceContractsResponse {
            data,
            meta: PageMeta::new(&page, found.total),
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::service_contract::fixtures::{
        code_of, registered, registered_with, request,
    };

    fn usecase(kit: &Kit) -> ListServiceContractsUseCase {
        ListServiceContractsUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn everything() -> ListServiceContractsRequest {
        ListServiceContractsRequest {
            page: None,
            per_page: None,
            partner_id: None,
            product_id: None,
            harvest_id: None,
            status: None,
            number: None,
            signed: None,
        }
    }

    #[tokio::test]
    async fn lists_the_companys_contracts_not_removed_latest_first_with_names() {
        let kit = Kit::new();
        let other = Kit::new();
        let first = registered(&kit).await;
        let second = registered(&kit).await;
        let removed = registered(&kit).await;
        registered(&other).await;
        kit.store.seed(|state| {
            for contract in &mut state.service_contracts {
                if contract.id() == removed.id() {
                    contract.remove();
                }
            }
        });

        let response = usecase(&kit)
            .handle(&kit.member(&["service_contract:read"]), everything())
            .await
            .unwrap();

        let ids: Vec<_> = response
            .data
            .iter()
            .map(|view| view.contract.id())
            .collect();
        assert_eq!(ids, [second.id(), first.id()]);
        assert_eq!(response.meta.total, 2);
        assert_eq!(response.labels.partner(kit.producer), Some("João da Silva"));
        assert_eq!(
            response
                .labels
                .product(kit.soybean.id)
                .map(|product| product.name.as_str()),
            Some("Soja")
        );
        assert_eq!(
            response.labels.harvest(kit.harvest.id),
            Some("Soja 2025/26")
        );
        assert!(response.data.iter().all(|view| view.flagged.is_none()));
    }

    #[tokio::test]
    async fn filters_by_status_number_partner_and_signed() {
        let kit = Kit::new();
        let mut typed = request(&kit);
        typed.number = Some("CT-9".to_string());
        let numbered = registered_with(&kit, typed).await;
        let closed = registered(&kit).await;
        kit.store.seed(|state| {
            for contract in &mut state.service_contracts {
                if contract.id() == closed.id() {
                    contract.close();
                }
            }
        });
        let usecase = usecase(&kit);

        let open = usecase
            .handle(
                &kit.owner(),
                ListServiceContractsRequest {
                    status: Some("open".to_string()),
                    ..everything()
                },
            )
            .await
            .unwrap();
        let by_number = usecase
            .handle(
                &kit.owner(),
                ListServiceContractsRequest {
                    number: Some(" ct-9 ".to_string()),
                    ..everything()
                },
            )
            .await
            .unwrap();
        let signed = usecase
            .handle(
                &kit.owner(),
                ListServiceContractsRequest {
                    signed: Some(true),
                    ..everything()
                },
            )
            .await
            .unwrap();
        let other_partner = usecase
            .handle(
                &kit.owner(),
                ListServiceContractsRequest {
                    partner_id: Some(kit.buyer),
                    ..everything()
                },
            )
            .await
            .unwrap();

        assert_eq!(open.data.len(), 1);
        assert_eq!(open.data[0].contract.id(), numbered.id());
        assert_eq!(by_number.data[0].contract.id(), numbered.id());
        assert!(signed.data.is_empty());
        assert!(other_partner.data.is_empty());
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        ListServiceContractsRequest {
                            status: Some("archived".to_string()),
                            ..everything()
                        }
                    )
                    .await
            ),
            "invalid:status"
        );
    }

    #[tokio::test]
    async fn needs_service_contract_read() {
        let kit = Kit::new();

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(&kit.member(&["contract:read"]), everything())
                    .await
            ),
            "forbidden:service_contract:read"
        );
    }
}
