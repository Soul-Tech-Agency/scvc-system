use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{CREATE, UPDATE, find_contract, require_any};
use crate::application::repositories::traits::partner_contract_repository::OpenToDeliverQuery;
use crate::application::usecases::{Ports, Repositories, find_product, require_partner};

pub const BALANCE_READ: &str = "stock_balance:read";

pub struct PartnerContractSellerBalanceRequest {
    pub seller_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Uuid,
    pub exclude_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SellerBalance {
    pub balance: i64,
    pub open_to_deliver: i64,
    pub available: i64,
}

pub struct PartnerContractSellerBalanceResponse {
    pub data: Option<SellerBalance>,
}

pub struct PartnerContractSellerBalanceUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl PartnerContractSellerBalanceUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    async fn require_harvest(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<(), UseCaseError> {
        let found = self
            .ports
            .harvests
            .find(company_id, &[harvest_id])
            .await?
            .iter()
            .any(|harvest| harvest.id == harvest_id);
        if found {
            Ok(())
        } else {
            Err(UseCaseError::NotFound("harvest"))
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PartnerContractSellerBalanceRequest,
    ) -> Result<PartnerContractSellerBalanceResponse, UseCaseError> {
        require_any(actor, &[CREATE, UPDATE])?;
        if !actor.has(BALANCE_READ) {
            return Ok(PartnerContractSellerBalanceResponse { data: None });
        }

        let company_id = actor.company_id();
        require_partner(&self.ports, company_id, request.seller_id).await?;
        find_product(&self.ports, company_id, request.product_id).await?;
        self.require_harvest(company_id, request.harvest_id).await?;
        if let Some(exclude_id) = request.exclude_id {
            find_contract(&self.repositories, company_id, exclude_id).await?;
        }
        let balance = self
            .ports
            .stock
            .quantity(
                company_id,
                request.product_id,
                Some(request.seller_id),
                Some(request.harvest_id),
            )
            .await?;
        let open_to_deliver = self
            .repositories
            .partner_contracts
            .open_to_deliver(
                company_id,
                OpenToDeliverQuery {
                    seller_id: request.seller_id,
                    product_id: request.product_id,
                    harvest_id: request.harvest_id,
                    exclude_id: request.exclude_id,
                },
            )
            .await?;
        Ok(PartnerContractSellerBalanceResponse {
            data: Some(SellerBalance {
                balance,
                open_to_deliver,
                available: balance.saturating_sub(open_to_deliver),
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::application::usecases::partner_contract::fixtures::{link, ready, registered};

    fn usecase(kit: &Kit) -> PartnerContractSellerBalanceUseCase {
        PartnerContractSellerBalanceUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn request(kit: &Kit) -> PartnerContractSellerBalanceRequest {
        PartnerContractSellerBalanceRequest {
            seller_id: kit.producer,
            product_id: kit.soybean.id,
            harvest_id: kit.harvest.id,
            exclude_id: None,
        }
    }

    #[tokio::test]
    async fn the_balance_less_what_his_other_open_contracts_still_owe_may_be_negative() {
        let kit = ready();
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            sacks(1_500),
        );
        let first = registered(&kit).await;
        let second = registered(&kit).await;
        let withdrawal = kit.withdrawal(300, "2026-03-10T12:00:00Z");
        link(&kit, &withdrawal, &first);
        let reader = kit.member(&["partner_contract:create", "stock_balance:read"]);

        let all = usecase(&kit)
            .handle(&reader, request(&kit))
            .await
            .unwrap()
            .data;
        let mut editing = request(&kit);
        editing.exclude_id = Some(second.id());
        let without_second = usecase(&kit).handle(&reader, editing).await.unwrap().data;

        assert_eq!(
            all,
            Some(SellerBalance {
                balance: sacks(1_500),
                open_to_deliver: sacks(1_700),
                available: sacks(-200),
            })
        );
        assert_eq!(without_second.unwrap().open_to_deliver, sacks(700));
    }

    #[tokio::test]
    async fn without_stock_balance_read_the_answer_is_null_before_any_lookup() {
        let kit = ready();
        let other = Kit::new();
        let mut foreign = request(&kit);
        foreign.seller_id = other.producer;
        foreign.exclude_id = Some(Uuid::now_v7());

        for member in [
            kit.member(&["partner_contract:create"]),
            kit.member(&["partner_contract:update"]),
        ] {
            assert_eq!(
                usecase(&kit)
                    .handle(&member, request(&kit))
                    .await
                    .unwrap()
                    .data,
                None
            );
            assert_eq!(
                usecase(&kit)
                    .handle(
                        &member,
                        PartnerContractSellerBalanceRequest {
                            ..foreign_copy(&foreign)
                        }
                    )
                    .await
                    .unwrap()
                    .data,
                None
            );
        }
        assert_eq!(kit.partners.name_lookups(), 0);
    }

    fn foreign_copy(
        request: &PartnerContractSellerBalanceRequest,
    ) -> PartnerContractSellerBalanceRequest {
        PartnerContractSellerBalanceRequest {
            seller_id: request.seller_id,
            product_id: request.product_id,
            harvest_id: request.harvest_id,
            exclude_id: request.exclude_id,
        }
    }

    #[tokio::test]
    async fn ids_of_another_company_are_not_found_for_a_reader() {
        let kit = ready();
        let other = ready();
        let other_contract = registered(&other).await;
        let owner = kit.owner();
        let mut seller = request(&kit);
        seller.seller_id = other.producer;
        let mut product = request(&kit);
        product.product_id = other.soybean.id;
        let mut harvest = request(&kit);
        harvest.harvest_id = other.harvest.id;
        let mut excluded = request(&kit);
        excluded.exclude_id = Some(other_contract.id());

        for (request, entity) in [
            (seller, "partner"),
            (product, "product"),
            (harvest, "harvest"),
            (excluded, "partner_contract"),
        ] {
            assert!(matches!(
                usecase(&kit).handle(&owner, request).await,
                Err(UseCaseError::NotFound(found)) if found == entity
            ));
        }
    }

    #[tokio::test]
    async fn needs_create_or_update() {
        let kit = ready();

        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.member(&["partner_contract:read", "stock_balance:read"]),
                    request(&kit)
                )
                .await,
            Err(UseCaseError::Forbidden("partner_contract:create"))
        ));
    }
}
