use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Actor, Caller, UseCaseError};
use uuid::Uuid;

use super::list_connections::{CompanyNames, ConnectionEntry, company_names};
use super::remove_row;
use crate::application::ports::assistant_companies::AssistantCompanyDirectory;
use crate::application::repositories::traits::assistant_repository::{
    AssistantRepository, RowRemoval,
};
use crate::application::usecases::{conflict, require_system};
use crate::enterprise::entities::assistant_connection::{CompanyRemoval, CompanyRemovalReason};

pub struct RemoveCompanyRequest {
    pub connection_id: Uuid,
    pub row_id: Uuid,
}

pub struct RemoveCompanyResponse {
    pub data: ConnectionEntry,
    pub names: CompanyNames,
}

pub struct RemoveCompanyUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
    companies: Arc<dyn AssistantCompanyDirectory>,
}

impl RemoveCompanyUseCase {
    pub fn new(
        assistant_repository: Arc<dyn AssistantRepository>,
        companies: Arc<dyn AssistantCompanyDirectory>,
    ) -> Self {
        Self {
            assistant_repository,
            companies,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveCompanyRequest,
    ) -> Result<RemoveCompanyResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        let not_found = UseCaseError::NotFound("assistant_connection");
        if actor.caller().assistant_connection_id().is_some() {
            return Err(not_found);
        }
        let connection = self
            .assistant_repository
            .find_connection(request.connection_id)
            .await?
            .filter(|connection| !connection.is_revoked())
            .ok_or(not_found)?;
        let member = connection.user_id == user_id;
        let (reason, only_company) = if member {
            (CompanyRemovalReason::Member, None)
        } else {
            (CompanyRemovalReason::Owner, Some(actor.company_id()))
        };
        let row = connection
            .active_companies()
            .find(|company| {
                company.id == request.row_id
                    && only_company.is_none_or(|company_id| company_id == company.company_id)
            })
            .ok_or(UseCaseError::NotFound("assistant_connection"))?;
        if !member {
            actor.require_owner()?;
        }
        let company_id = row.company_id;

        let removal = RowRemoval {
            connection_id: connection.id,
            row_id: row.id,
            only_company,
            reason,
            removed_by: Some(user_id),
            removed_at: Utc::now(),
        };
        let result = remove_row(
            self.assistant_repository.as_ref(),
            actor,
            &connection,
            removal,
        )
        .await?;
        if result == CompanyRemoval::NotActive {
            return Err(conflict(
                "conflict",
                "Essa empresa já tinha saído desta conexão.",
            ));
        }
        let connection = self
            .assistant_repository
            .find_connection(connection.id)
            .await?
            .ok_or(UseCaseError::NotFound("assistant_connection"))?;
        if member {
            let names = company_names(self.companies.as_ref(), [&connection]).await?;
            return Ok(RemoveCompanyResponse {
                data: ConnectionEntry::Own(connection),
                names,
            });
        }
        Ok(RemoveCompanyResponse {
            data: ConnectionEntry::company(connection, company_id)
                .ok_or(UseCaseError::NotFound("assistant_connection"))?,
            names: CompanyNames::new(),
        })
    }
}

pub struct RemoveLostCompanyRequest {
    pub connection_id: Uuid,
    pub row_id: Uuid,
    pub reason: CompanyRemovalReason,
}

pub struct RemoveLostCompanyResponse {
    pub data: CompanyRemoval,
}

pub struct RemoveLostCompanyUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
}

impl RemoveLostCompanyUseCase {
    pub fn new(assistant_repository: Arc<dyn AssistantRepository>) -> Self {
        Self {
            assistant_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: RemoveLostCompanyRequest,
    ) -> Result<RemoveLostCompanyResponse, UseCaseError> {
        require_system(caller)?;
        let Some(connection) = self
            .assistant_repository
            .find_connection(request.connection_id)
            .await?
        else {
            return Ok(RemoveLostCompanyResponse {
                data: CompanyRemoval::NotActive,
            });
        };
        let removal = RowRemoval {
            connection_id: connection.id,
            row_id: request.row_id,
            only_company: None,
            reason: request.reason,
            removed_by: None,
            removed_at: Utc::now(),
        };
        let data = remove_row(
            self.assistant_repository.as_ref(),
            caller,
            &connection,
            removal,
        )
        .await?;
        Ok(RemoveLostCompanyResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::application::ports::fakes::assistant_companies::FakeAssistantCompanyDirectory;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::{connection_in, user_caller};
    use crate::enterprise::entities::assistant_connection::{AssistantConnection, RevokeReason};
    use crate::enterprise::value_objects::assistant_scope::AssistantScope;

    fn member(user_id: Uuid, company_id: Uuid, owner: bool) -> Actor {
        Actor::user(None, user_id, company_id, owner, BTreeSet::new())
    }

    struct Setup {
        repository: Arc<FakeAssistantRepository>,
        usecase: RemoveCompanyUseCase,
        stored: AssistantConnection,
        farm: Uuid,
        merchant: Uuid,
    }

    fn setup() -> Setup {
        let (farm, merchant) = (Uuid::now_v7(), Uuid::now_v7());
        let stored = connection_in(
            Uuid::now_v7(),
            &[
                (farm, AssistantScope::Full),
                (merchant, AssistantScope::Read),
            ],
        );
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![stored.clone()],
            vec![],
        ));
        let directory = FakeAssistantCompanyDirectory::default();
        directory.name(farm, "Fazenda Boa Vista");
        Setup {
            usecase: RemoveCompanyUseCase::new(repository.clone(), Arc::new(directory)),
            repository,
            stored,
            farm,
            merchant,
        }
    }

    fn request(setup: &Setup, index: usize) -> RemoveCompanyRequest {
        RemoveCompanyRequest {
            connection_id: setup.stored.id,
            row_id: setup.stored.companies[index].id,
        }
    }

    #[tokio::test]
    async fn the_member_removes_any_company_of_his_connection_and_then_the_last_revokes_it() {
        let setup = setup();
        let ana = member(setup.stored.user_id, setup.merchant, false);

        let first = setup
            .usecase
            .handle(&ana, request(&setup, 0))
            .await
            .unwrap();

        let ConnectionEntry::Own(after) = &first.data else {
            panic!("own view");
        };
        assert!(!after.is_revoked());
        assert_eq!(
            after.companies[0].removed_reason,
            Some(CompanyRemovalReason::Member)
        );
        assert_eq!(
            first.names.get(&setup.farm).map(String::as_str),
            Some("Fazenda Boa Vista")
        );
        setup
            .usecase
            .handle(&ana, request(&setup, 1))
            .await
            .unwrap();
        assert_eq!(
            setup
                .repository
                .connection(setup.stored.id)
                .unwrap()
                .revoked_reason,
            Some(RevokeReason::NoCompany)
        );
        let actions: Vec<(String, Option<Uuid>)> = setup
            .repository
            .actions()
            .into_iter()
            .map(|action| (action.action, action.company_id))
            .collect();
        assert_eq!(
            actions,
            [
                (
                    "auth.assistant_connection.remove_company".to_string(),
                    Some(setup.farm)
                ),
                (
                    "auth.assistant_connection.remove_company".to_string(),
                    Some(setup.merchant)
                ),
                (
                    "auth.assistant_connection.revoke".to_string(),
                    Some(setup.merchant)
                ),
            ]
        );
    }

    #[tokio::test]
    async fn an_owner_removes_only_his_companys_row() {
        let setup = setup();
        let owner_of_merchant = member(Uuid::now_v7(), setup.merchant, true);

        assert!(matches!(
            setup
                .usecase
                .handle(&owner_of_merchant, request(&setup, 0))
                .await,
            Err(UseCaseError::NotFound("assistant_connection"))
        ));
        let removed = setup
            .usecase
            .handle(&owner_of_merchant, request(&setup, 1))
            .await
            .unwrap();

        let ConnectionEntry::Company(found) = removed.data else {
            panic!("company view");
        };
        assert_eq!(found.connection.companies[0].company_id, setup.merchant);
        assert_eq!(
            found.connection.companies[0].removed_reason,
            Some(CompanyRemovalReason::Owner)
        );
        assert_eq!(found.other_companies, 1);
        assert!(
            setup
                .repository
                .connection(setup.stored.id)
                .unwrap()
                .active_company(setup.farm)
                .is_some()
        );
    }

    #[tokio::test]
    async fn a_member_who_is_not_owner_nor_the_assistant_can_remove_it() {
        let setup = setup();
        let assistant = member(setup.stored.user_id, setup.farm, false)
            .with_assistant_connection(setup.stored.id);

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &member(Uuid::now_v7(), setup.merchant, false),
                    request(&setup, 1)
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(matches!(
            setup.usecase.handle(&assistant, request(&setup, 1)).await,
            Err(UseCaseError::NotFound("assistant_connection"))
        ));
        assert!(setup.repository.actions().is_empty());
    }

    #[tokio::test]
    async fn the_system_removes_a_lost_company_once() {
        let setup = setup();
        let usecase = RemoveLostCompanyUseCase::new(setup.repository.clone());
        let lost = |index: usize| RemoveLostCompanyRequest {
            connection_id: setup.stored.id,
            row_id: setup.stored.companies[index].id,
            reason: CompanyRemovalReason::MembershipLost,
        };

        let first = usecase
            .handle(&Caller::system(None), lost(0))
            .await
            .unwrap()
            .data;
        let again = usecase
            .handle(&Caller::system(None), lost(0))
            .await
            .unwrap()
            .data;
        let last = usecase
            .handle(&Caller::system(None), lost(1))
            .await
            .unwrap()
            .data;

        assert_eq!(first, CompanyRemoval::Removed);
        assert_eq!(again, CompanyRemoval::NotActive);
        assert_eq!(last, CompanyRemoval::ConnectionRevoked);
        assert!(matches!(
            usecase
                .handle(&user_caller(setup.stored.user_id), lost(1))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
