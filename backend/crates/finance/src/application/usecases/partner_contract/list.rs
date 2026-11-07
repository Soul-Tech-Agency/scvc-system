use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{PartnerContractView, READ, require_member, views};
use crate::application::repositories::traits::partner_contract_repository::PartnerContractFilter;
use crate::application::usecases::{Labels, Ports, Repositories, invalid, page};

pub struct ListPartnerContractsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub status: Option<String>,
    pub seller_id: Option<Uuid>,
    pub buyer_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub number: Option<String>,
}

pub struct ListPartnerContractsResponse {
    pub data: Vec<PartnerContractView>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListPartnerContractsUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn open_filter(status: Option<&str>) -> Result<Option<bool>, UseCaseError> {
    match status.map(str::trim).filter(|status| !status.is_empty()) {
        None => Ok(None),
        Some("open") => Ok(Some(true)),
        Some("closed") => Ok(Some(false)),
        Some(_) => Err(invalid("status", "Situação inválida: use open ou closed.")),
    }
}

impl ListPartnerContractsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPartnerContractsRequest,
    ) -> Result<ListPartnerContractsResponse, UseCaseError> {
        require_member(actor, READ)?;
        let page = page(request.page, request.per_page)?;
        let filter = PartnerContractFilter {
            open: open_filter(request.status.as_deref())?,
            seller_id: request.seller_id,
            buyer_id: request.buyer_id,
            product_id: request.product_id,
            harvest_id: request.harvest_id,
            number: request
                .number
                .map(|number| number.trim().to_string())
                .filter(|number| !number.is_empty()),
        };

        let found = self
            .repositories
            .partner_contracts
            .list(actor.company_id(), &filter, &page)
            .await?;
        let viewed = views(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            found.items,
            false,
        )
        .await?;
        Ok(ListPartnerContractsResponse {
            data: viewed.views,
            meta: PageMeta::new(&page, found.total),
            labels: viewed.labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::application::usecases::partner_contract::fixtures::{
        link, ready, registered, stored,
    };

    fn request() -> ListPartnerContractsRequest {
        ListPartnerContractsRequest {
            page: None,
            per_page: None,
            status: None,
            seller_id: None,
            buyer_id: None,
            product_id: None,
            harvest_id: None,
            number: None,
        }
    }

    async fn listed(kit: &Kit, request: ListPartnerContractsRequest) -> Vec<Uuid> {
        ListPartnerContractsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.member(&["partner_contract:read"]), request)
            .await
            .unwrap()
            .data
            .iter()
            .map(|view| view.contract.id())
            .collect()
    }

    #[tokio::test]
    async fn lists_latest_first_with_delivered_and_no_loads_leaving_removed_and_others_out() {
        let kit = ready();
        let other = ready();
        let first = registered(&kit).await;
        let second = registered(&kit).await;
        let removed = registered(&kit).await;
        registered(&other).await;
        kit.store.seed(|state| {
            for contract in &mut state.partner_contracts {
                if contract.id() == removed.id() {
                    contract.remove(Uuid::now_v7());
                }
            }
        });
        let withdrawal = kit.withdrawal(200, "2026-03-10T12:00:00Z");
        link(&kit, &withdrawal, &first);

        let response =
            ListPartnerContractsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request())
                .await
                .unwrap();

        assert_eq!(
            response
                .data
                .iter()
                .map(|view| view.contract.id())
                .collect::<Vec<_>>(),
            [second.id(), first.id()]
        );
        assert_eq!(response.meta.total, 2);
        assert_eq!(response.data[1].delivered, sacks(200));
        assert_eq!(response.data[1].to_deliver(), sacks(800));
        assert!(response.data.iter().all(|view| view.loads.is_none()));
    }

    #[tokio::test]
    async fn filters_by_status_parties_product_harvest_and_number() {
        let kit = ready();
        let open = registered(&kit).await;
        let closed = registered(&kit).await;
        kit.store.seed(|state| {
            for contract in &mut state.partner_contracts {
                if contract.id() == closed.id() {
                    contract.close(Uuid::now_v7());
                }
            }
        });
        let number = stored(&kit, open.id()).number().as_str().to_uppercase();

        let mut by_status = request();
        by_status.status = Some("closed".to_string());
        let mut by_number = request();
        by_number.number = Some(format!("  {number} "));
        let mut by_buyer = request();
        by_buyer.buyer_id = Some(kit.producer);
        let mut by_seller = request();
        by_seller.seller_id = Some(kit.producer);
        by_seller.product_id = Some(kit.soybean.id);
        by_seller.harvest_id = Some(kit.harvest.id);
        let mut blank = request();
        blank.number = Some("  ".to_string());

        assert_eq!(listed(&kit, by_status).await, [closed.id()]);
        assert_eq!(listed(&kit, by_number).await, [open.id()]);
        assert!(listed(&kit, by_buyer).await.is_empty());
        assert_eq!(listed(&kit, by_seller).await.len(), 2);
        assert_eq!(listed(&kit, blank).await.len(), 2);
    }

    #[tokio::test]
    async fn an_unknown_status_is_invalid_and_contract_read_is_not_enough() {
        let kit = ready();
        let usecase = ListPartnerContractsUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let mut bad = request();
        bad.status = Some("fechado".to_string());

        assert!(matches!(
            usecase.handle(&kit.owner(), bad).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "status",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&["contract:read"]), request())
                .await,
            Err(UseCaseError::Forbidden("partner_contract:read"))
        ));
    }
}
