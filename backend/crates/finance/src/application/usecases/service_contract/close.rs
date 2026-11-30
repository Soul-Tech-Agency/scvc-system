use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ServiceContractView, UPDATE, audited, find_contract, view_one};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Labels, Ports, Repositories};

pub struct CloseServiceContractRequest {
    pub id: Uuid,
}

pub struct CloseServiceContractResponse {
    pub data: ServiceContractView,
    pub labels: Labels,
}

pub struct CloseServiceContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl CloseServiceContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CloseServiceContractRequest,
    ) -> Result<CloseServiceContractResponse, UseCaseError> {
        actor.require(UPDATE)?;
        let stored = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        let mut contract = stored.clone();
        if stored.is_open() {
            contract.close();
            let mut changes = Changes::audited(audited(
                actor,
                "finance.service_contract.close",
                Some(&stored),
                &contract,
            ));
            changes.service.contracts.push(Stored::Changed(contract));
            self.repositories.unit_of_work.commit(changes).await?;
        }
        let saved = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        let (data, labels) =
            view_one(&self.repositories, &self.ports, actor.company_id(), saved).await?;
        Ok(CloseServiceContractResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::service_contract::fixtures::{
        code_of, linked, registered, ticket,
    };

    fn usecase(kit: &Kit) -> CloseServiceContractUseCase {
        CloseServiceContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    #[tokio::test]
    async fn closes_with_unbilled_links_audits_and_a_second_close_writes_nothing() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        linked(&kit, &contract, &ticket(&kit));

        let closed = usecase(&kit)
            .handle(
                &kit.member(&["service_contract:update"]),
                CloseServiceContractRequest { id: contract.id() },
            )
            .await
            .unwrap()
            .data
            .contract;
        let commits = kit.store.commits();
        usecase(&kit)
            .handle(
                &kit.owner(),
                CloseServiceContractRequest { id: contract.id() },
            )
            .await
            .unwrap();

        assert!(!closed.is_open());
        assert_eq!(closed.version(), contract.version() + 1);
        assert_eq!(kit.store.commits(), commits);
        assert!(
            kit.store
                .action_names()
                .contains(&"finance.service_contract.close".to_string())
        );
    }

    #[tokio::test]
    async fn needs_service_contract_update() {
        let kit = Kit::new();
        let contract = registered(&kit).await;

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.member(&["service_contract:read", "contract:update"]),
                        CloseServiceContractRequest { id: contract.id() }
                    )
                    .await
            ),
            "forbidden:service_contract:update"
        );
    }
}
