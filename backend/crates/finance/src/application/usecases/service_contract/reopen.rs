use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{ServiceContractView, UPDATE, audited, check_version, find_contract, named, view_one};
use crate::application::repositories::traits::service_contract_repository::CONTRACT_VERSION;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Labels, Ports, Repositories};

pub struct ReopenServiceContractRequest {
    pub id: Uuid,
    pub version: i64,
}

pub struct ReopenServiceContractResponse {
    pub data: ServiceContractView,
    pub labels: Labels,
}

pub struct ReopenServiceContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ReopenServiceContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReopenServiceContractRequest,
    ) -> Result<ReopenServiceContractResponse, UseCaseError> {
        actor.require(UPDATE)?;
        let stored = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        check_version(&stored, request.version)?;
        let mut contract = stored.clone();
        contract.reopen()?;
        let mut changes = Changes::audited(audited(
            actor,
            "finance.service_contract.reopen",
            Some(&stored),
            &contract,
        ));
        changes.service.contracts.push(Stored::Changed(contract));
        if let Err(error) = self.repositories.unit_of_work.commit(changes).await {
            return Err(explain(&self.repositories, actor.company_id(), request.id, error).await);
        }
        let saved = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        let (data, labels) =
            view_one(&self.repositories, &self.ports, actor.company_id(), saved).await?;
        Ok(ReopenServiceContractResponse { data, labels })
    }
}

async fn explain(
    repositories: &Repositories,
    company_id: Uuid,
    id: Uuid,
    error: RepositoryError,
) -> UseCaseError {
    if !named(&error, CONTRACT_VERSION) {
        return error.into();
    }
    match repositories.service_contracts.find(company_id, id).await {
        Ok(None) => UseCaseError::NotFound("service_contract"),
        Ok(Some(mut current)) => match current.reopen() {
            Err(refused) => refused.into(),
            Ok(()) => error.into(),
        },
        Err(found) => found.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::service_contract::close::{
        CloseServiceContractRequest, CloseServiceContractUseCase,
    };
    use crate::application::usecases::service_contract::fixtures::{
        code, code_of, registered, stored,
    };

    fn usecase(kit: &Kit) -> ReopenServiceContractUseCase {
        ReopenServiceContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    async fn closed(kit: &Kit) -> crate::enterprise::entities::service_contract::ServiceContract {
        let contract = registered(kit).await;
        CloseServiceContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                CloseServiceContractRequest { id: contract.id() },
            )
            .await
            .unwrap()
            .data
            .contract
    }

    #[tokio::test]
    async fn reopens_a_closed_contract_bumping_the_version_and_auditing_who_reopened() {
        let kit = Kit::new();
        let contract = closed(&kit).await;
        let member = kit.member(&["service_contract:update"]);

        let reopened = usecase(&kit)
            .handle(
                &member,
                ReopenServiceContractRequest {
                    id: contract.id(),
                    version: contract.version(),
                },
            )
            .await
            .unwrap()
            .data
            .contract;

        assert!(reopened.is_open());
        assert_eq!(reopened.status(), "open");
        assert_eq!(reopened.version(), contract.version() + 1);
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(action.action, "finance.service_contract.reopen");
        assert_eq!(action.actor, *member.caller().kind());
        assert!(!action.before.unwrap()["closed_at"].is_null());
        assert!(action.after.unwrap()["closed_at"].is_null());
        assert_eq!(action.subject_ids, [kit.producer]);
    }

    #[tokio::test]
    async fn an_open_contract_is_422_a_stale_version_409_and_another_companys_404() {
        let kit = Kit::new();
        let other = Kit::new();
        let open = registered(&kit).await;
        let contract = closed(&kit).await;
        let foreign = closed(&other).await;
        let usecase = usecase(&kit);

        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        ReopenServiceContractRequest {
                            id: open.id(),
                            version: open.version()
                        }
                    )
                    .await
            ),
            "service_contract_open"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        ReopenServiceContractRequest {
                            id: contract.id(),
                            version: contract.version() - 1
                        }
                    )
                    .await
            ),
            "conflict"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        ReopenServiceContractRequest {
                            id: foreign.id(),
                            version: foreign.version()
                        }
                    )
                    .await
            ),
            "not_found:service_contract"
        );
        kit.store.seed(|state| {
            for stored in &mut state.service_contracts {
                if stored.id() == contract.id() {
                    stored.remove();
                }
            }
        });
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        ReopenServiceContractRequest {
                            id: contract.id(),
                            version: contract.version()
                        }
                    )
                    .await
            ),
            "not_found:service_contract"
        );
        assert!(stored(&kit, open.id()).is_open());
    }

    fn lost_race() -> RepositoryError {
        RepositoryError::Conflict(CONTRACT_VERSION.to_string())
    }

    #[tokio::test]
    async fn a_lost_race_answers_from_the_contract_as_it_is_now() {
        let kit = Kit::new();
        let contract = closed(&kit).await;
        let company_id = kit.owner().company_id();

        assert_eq!(
            code(&explain(&kit.repositories, company_id, contract.id(), lost_race()).await),
            "conflict"
        );
        kit.store.seed(|state| {
            for stored in &mut state.service_contracts {
                if stored.id() == contract.id() {
                    stored.reopen().unwrap();
                }
            }
        });
        assert_eq!(
            code(&explain(&kit.repositories, company_id, contract.id(), lost_race()).await),
            "service_contract_open"
        );
        kit.store.seed(|state| {
            for stored in &mut state.service_contracts {
                if stored.id() == contract.id() {
                    stored.remove();
                }
            }
        });
        assert_eq!(
            code(&explain(&kit.repositories, company_id, contract.id(), lost_race()).await),
            "not_found:service_contract"
        );
    }

    #[tokio::test]
    async fn needs_service_contract_update() {
        let kit = Kit::new();
        let contract = closed(&kit).await;

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.member(&["service_contract:read"]),
                        ReopenServiceContractRequest {
                            id: contract.id(),
                            version: contract.version()
                        }
                    )
                    .await
            ),
            "forbidden:service_contract:update"
        );
    }
}
