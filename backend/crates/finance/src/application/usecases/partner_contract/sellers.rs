use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{READ, require_member};
use crate::application::usecases::{Ports, Repositories};

pub struct ListPartnerContractSellersRequest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerContractSeller {
    pub partner_id: Uuid,
    pub name: Option<String>,
    pub is_shareholder: bool,
}

pub struct ListPartnerContractSellersResponse {
    pub data: Vec<PartnerContractSeller>,
}

pub struct ListPartnerContractSellersUseCase {
    repositories: Repositories,
    ports: Ports,
}

pub fn by_name<T>(items: &mut [T], name: impl Fn(&T) -> (Option<&str>, Uuid)) {
    items.sort_by(|a, b| {
        let (a_name, a_id) = name(a);
        let (b_name, b_id) = name(b);
        (a_name.is_none(), a_name.map(str::to_lowercase), a_id).cmp(&(
            b_name.is_none(),
            b_name.map(str::to_lowercase),
            b_id,
        ))
    });
}

impl ListPartnerContractSellersUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: ListPartnerContractSellersRequest,
    ) -> Result<ListPartnerContractSellersResponse, UseCaseError> {
        require_member(actor, READ)?;

        let ids = self
            .repositories
            .partner_contracts
            .seller_ids(actor.company_id())
            .await?;
        if ids.is_empty() {
            return Ok(ListPartnerContractSellersResponse { data: Vec::new() });
        }
        let settings = self.repositories.settings.get(actor.company_id()).await?;
        let mut names = self.ports.partners.names(actor.company_id(), &ids).await?;
        let mut data: Vec<PartnerContractSeller> = ids
            .into_iter()
            .map(|partner_id| PartnerContractSeller {
                partner_id,
                name: names.remove(&partner_id),
                is_shareholder: settings.shareholder_ids().contains(&partner_id),
            })
            .collect();
        by_name(&mut data, |seller| {
            (seller.name.as_deref(), seller.partner_id)
        });
        Ok(ListPartnerContractSellersResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::partner_contract::fixtures::{
        ready, registered, request, shareholders,
    };
    use crate::application::usecases::partner_contract::register::RegisterPartnerContractUseCase;

    #[tokio::test]
    async fn every_seller_of_a_contract_not_removed_with_former_and_purged_ones() {
        let kit = ready();
        let ghost = Uuid::now_v7();
        kit.partners.set(kit.company_id, ghost, "Carlito");
        shareholders(&kit, &[kit.producer, ghost]);
        registered(&kit).await;
        let mut by_ghost = request(&kit);
        by_ghost.seller_id = ghost;
        RegisterPartnerContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), by_ghost)
            .await
            .unwrap();
        shareholders(&kit, &[kit.producer]);
        kit.partners.remove(kit.company_id, ghost);

        let data =
            ListPartnerContractSellersUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["partner_contract:read"]),
                    ListPartnerContractSellersRequest,
                )
                .await
                .unwrap()
                .data;

        assert_eq!(
            data,
            [
                PartnerContractSeller {
                    partner_id: kit.producer,
                    name: Some("João da Silva".to_string()),
                    is_shareholder: true,
                },
                PartnerContractSeller {
                    partner_id: ghost,
                    name: None,
                    is_shareholder: false,
                },
            ]
        );
    }

    #[tokio::test]
    async fn needs_partner_contract_read() {
        let kit = Kit::new();

        assert!(matches!(
            ListPartnerContractSellersUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["partner_contract:create"]),
                    ListPartnerContractSellersRequest
                )
                .await,
            Err(UseCaseError::Forbidden("partner_contract:read"))
        ));
    }
}
