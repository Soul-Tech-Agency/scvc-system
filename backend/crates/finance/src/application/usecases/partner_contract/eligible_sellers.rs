use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::sellers::by_name;
use super::{CREATE, require_member};
use crate::application::usecases::{Ports, Repositories};

pub struct ListEligibleSellersRequest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EligibleSeller {
    pub partner_id: Uuid,
    pub name: String,
}

pub struct ListEligibleSellersResponse {
    pub data: Vec<EligibleSeller>,
}

pub struct ListEligibleSellersUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListEligibleSellersUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: ListEligibleSellersRequest,
    ) -> Result<ListEligibleSellersResponse, UseCaseError> {
        require_member(actor, CREATE)?;

        let settings = self.repositories.settings.get(actor.company_id()).await?;
        let ids = settings.shareholder_ids();
        if ids.is_empty() {
            return Ok(ListEligibleSellersResponse { data: Vec::new() });
        }
        let names = self.ports.partners.names(actor.company_id(), ids).await?;
        let mut data: Vec<EligibleSeller> = ids
            .iter()
            .filter_map(|id| {
                names.get(id).map(|name| EligibleSeller {
                    partner_id: *id,
                    name: name.clone(),
                })
            })
            .collect();
        by_name(&mut data, |seller| {
            (Some(seller.name.as_str()), seller.partner_id)
        });
        Ok(ListEligibleSellersResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::partner_contract::fixtures::shareholders;

    fn usecase(kit: &Kit) -> ListEligibleSellersUseCase {
        ListEligibleSellersUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    #[tokio::test]
    async fn the_current_shareholders_with_a_partner_by_name_for_create_alone() {
        let kit = Kit::new();
        let ana = Uuid::now_v7();
        kit.partners.set(kit.company_id, ana, "Ana Sócia");
        let purged = Uuid::now_v7();
        shareholders(&kit, &[kit.producer, purged, ana]);

        let data = usecase(&kit)
            .handle(
                &kit.member(&["partner_contract:create"]),
                ListEligibleSellersRequest,
            )
            .await
            .unwrap()
            .data;

        assert_eq!(
            data,
            [
                EligibleSeller {
                    partner_id: ana,
                    name: "Ana Sócia".to_string(),
                },
                EligibleSeller {
                    partner_id: kit.producer,
                    name: "João da Silva".to_string(),
                },
            ]
        );
    }

    #[tokio::test]
    async fn read_or_update_alone_cannot_list_them_nor_an_assistant_connection() {
        let kit = Kit::new();
        shareholders(&kit, &[kit.producer]);

        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.member(&["partner_contract:read", "partner_contract:update"]),
                    ListEligibleSellersRequest
                )
                .await,
            Err(UseCaseError::Forbidden("partner_contract:create"))
        ));
        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.owner().with_assistant_connection(Uuid::now_v7()),
                    ListEligibleSellersRequest
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
