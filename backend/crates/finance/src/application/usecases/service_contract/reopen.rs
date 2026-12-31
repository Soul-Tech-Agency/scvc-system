use serde_json::json;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{
    ServiceContractView, audited, check_version, contract_json, find_contract, named, view_one,
};
use crate::application::repositories::traits::service_contract_repository::CONTRACT_VERSION;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Labels, Ports, Repositories};
use crate::enterprise::value_objects::reopen_reason::ReopenReason;

pub struct ReopenServiceContractRequest {
    pub id: Uuid,
    pub version: i64,
    pub reason: String,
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
        actor.require_owner()?;
        actor.caller().require_user()?;
        if actor.caller().assistant_connection_id().is_some() {
            return Err(UseCaseError::Forbidden("owner"));
        }
        let reason = ReopenReason::parse(&request.reason)?;
        let stored = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        check_version(&stored, request.version)?;
        let mut contract = stored.clone();
        contract.reopen()?;
        let mut after = contract_json(&contract);
        after["reopen_reason"] = json!(reason.as_str());
        let mut changes = Changes::audited(
            audited(
                actor,
                "finance.service_contract.reopen",
                Some(&stored),
                &contract,
            )
            .after(after)
            .personal_fields(["/notes", "/reopen_reason"])
            .read_permission("service_contract:read"),
        );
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
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::service_contract::close::{
        CloseServiceContractRequest, CloseServiceContractUseCase,
    };
    use crate::application::usecases::service_contract::fixtures::{
        code, code_of, registered, stored,
    };

    const REASON: &str = "Fechado antes da última carga.";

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
        let owner = kit.owner();

        let reopened = usecase(&kit)
            .handle(
                &owner,
                ReopenServiceContractRequest {
                    id: contract.id(),
                    version: contract.version(),
                    reason: format!(" {REASON} "),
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
        assert_eq!(action.actor, *owner.caller().kind());
        assert!(!action.before.unwrap()["closed_at"].is_null());
        let after = action.after.unwrap();
        assert!(after["closed_at"].is_null());
        assert_eq!(after["reopen_reason"], REASON);
        assert_eq!(action.personal_fields, ["/notes", "/reopen_reason"]);
        assert_eq!(
            action.read_permission.as_deref(),
            Some("service_contract:read")
        );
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
                            version: open.version(),
                            reason: REASON.to_string(),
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
                            version: contract.version() - 1,
                            reason: REASON.to_string(),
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
                            version: foreign.version(),
                            reason: REASON.to_string(),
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
                            version: contract.version(),
                            reason: REASON.to_string(),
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
    async fn only_the_owner_on_the_screen_reopens_and_with_a_reason() {
        let kit = Kit::new();
        let contract = closed(&kit).await;
        let request = |reason: &str| ReopenServiceContractRequest {
            id: contract.id(),
            version: contract.version(),
            reason: reason.to_string(),
        };
        let everything = ["service_contract:read", "service_contract:update"];
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            kit.company_id,
            everything.map(str::to_string).into(),
        );
        let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());

        for actor in [kit.member(&everything), key, assistant] {
            assert!(matches!(
                usecase(&kit).handle(&actor, request(REASON)).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        for reason in ["", "   ", "curto"] {
            assert!(matches!(
                usecase(&kit).handle(&kit.owner(), request(reason)).await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "reason",
                    ..
                }))
            ));
        }
        assert!(!stored(&kit, contract.id()).is_open());
    }
}
