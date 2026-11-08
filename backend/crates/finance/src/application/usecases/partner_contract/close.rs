use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    PartnerContractView, UPDATE, changed, check_version, find_contract, require_member, view_one,
};
use crate::application::usecases::{Labels, Ports, Repositories};

pub struct ClosePartnerContractRequest {
    pub id: Uuid,
    pub version: i64,
}

pub struct ClosePartnerContractResponse {
    pub data: PartnerContractView,
    pub labels: Labels,
}

pub struct ClosePartnerContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ClosePartnerContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ClosePartnerContractRequest,
    ) -> Result<ClosePartnerContractResponse, UseCaseError> {
        require_member(actor, UPDATE)?;
        let by = actor.caller().require_user()?;

        let stored = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        check_version(&stored, request.version)?;
        let mut contract = stored.clone();
        contract.close(by);
        if contract != stored {
            self.repositories
                .unit_of_work
                .commit(changed(
                    actor,
                    "finance.partner_contract.close",
                    &stored,
                    &contract,
                ))
                .await?;
        }
        let current = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        let (data, labels) =
            view_one(&self.repositories, &self.ports, actor.company_id(), current).await?;
        Ok(ClosePartnerContractResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::partner_contract::fixtures::{
        ready, registered, shareholders, stored,
    };
    use crate::application::usecases::partner_contract::reopen::{
        ReopenPartnerContractRequest, ReopenPartnerContractUseCase,
    };

    fn close(kit: &Kit) -> ClosePartnerContractUseCase {
        ClosePartnerContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    #[tokio::test]
    async fn closes_once_reopens_and_audits_each_with_the_member() {
        let kit = ready();
        let contract = registered(&kit).await;
        let member = kit.member(&["partner_contract:update"]);

        let closed = close(&kit)
            .handle(
                &member,
                ClosePartnerContractRequest {
                    id: contract.id(),
                    version: 0,
                },
            )
            .await
            .unwrap()
            .data
            .contract;
        close(&kit)
            .handle(
                &member,
                ClosePartnerContractRequest {
                    id: contract.id(),
                    version: 1,
                },
            )
            .await
            .unwrap();
        let reopened =
            ReopenPartnerContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &member,
                    ReopenPartnerContractRequest {
                        id: contract.id(),
                        version: 1,
                    },
                )
                .await
                .unwrap()
                .data
                .contract;

        assert_eq!(closed.closed().unwrap().by, member.user_id().unwrap());
        assert!(reopened.is_open());
        assert_eq!(reopened.version(), 2);
        assert_eq!(
            kit.store.action_names(),
            [
                "finance.partner_contract.create",
                "finance.partner_contract.close",
                "finance.partner_contract.reopen"
            ]
        );
    }

    #[tokio::test]
    async fn a_former_shareholders_contract_can_still_be_closed() {
        let kit = ready();
        let contract = registered(&kit).await;
        shareholders(&kit, &[]);

        close(&kit)
            .handle(
                &kit.owner(),
                ClosePartnerContractRequest {
                    id: contract.id(),
                    version: 0,
                },
            )
            .await
            .unwrap();

        assert!(!stored(&kit, contract.id()).is_open());
    }

    #[tokio::test]
    async fn needs_partner_contract_update_and_the_current_version() {
        let kit = ready();
        let contract = registered(&kit).await;

        assert!(matches!(
            close(&kit)
                .handle(
                    &kit.member(&["contract:update", "partner_contract:read"]),
                    ClosePartnerContractRequest {
                        id: contract.id(),
                        version: 0,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("partner_contract:update"))
        ));
        assert!(matches!(
            close(&kit)
                .handle(
                    &kit.owner(),
                    ClosePartnerContractRequest {
                        id: contract.id(),
                        version: 3,
                    }
                )
                .await,
            Err(UseCaseError::Repository(_))
        ));
    }

    #[tokio::test]
    async fn an_integration_key_cannot_close_even_with_the_permission() {
        let kit = ready();
        let contract = registered(&kit).await;
        let key = crate::application::usecases::partner_contract::fixtures::key(
            &kit,
            &["partner_contract:update"],
        );

        let refused = close(&kit)
            .handle(
                &key,
                ClosePartnerContractRequest {
                    id: contract.id(),
                    version: 0,
                },
            )
            .await;

        assert!(matches!(refused, Err(UseCaseError::Forbidden("user"))));
        assert!(stored(&kit, contract.id()).is_open());
    }

    #[tokio::test]
    async fn an_integration_key_with_the_permission_can_reopen() {
        let kit = ready();
        let contract = registered(&kit).await;
        close(&kit)
            .handle(
                &kit.member(&["partner_contract:update"]),
                ClosePartnerContractRequest {
                    id: contract.id(),
                    version: 0,
                },
            )
            .await
            .unwrap();
        let key = crate::application::usecases::partner_contract::fixtures::key(
            &kit,
            &["partner_contract:update"],
        );

        ReopenPartnerContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &key,
                ReopenPartnerContractRequest {
                    id: contract.id(),
                    version: 1,
                },
            )
            .await
            .unwrap();

        assert!(stored(&kit, contract.id()).is_open());
    }
}
