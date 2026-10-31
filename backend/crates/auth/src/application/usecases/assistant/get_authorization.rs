use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::list_connections::{CompanyNames, company_names};
use crate::application::ports::assistant_companies::{AssistantCompany, AssistantCompanyDirectory};
use crate::application::repositories::traits::assistant_repository::AssistantRepository;
use crate::enterprise::entities::assistant_authorization::AssistantAuthorization;
use crate::enterprise::entities::assistant_connection::AssistantConnection;

pub struct GetAuthorizationRequest {
    pub id: Uuid,
}

pub struct AuthorizationView {
    pub authorization: AssistantAuthorization,
    pub companies: Vec<AssistantCompany>,
    pub multi_company: bool,
    pub replaces: Option<AssistantConnection>,
    pub names: CompanyNames,
}

pub struct GetAuthorizationResponse {
    pub data: AuthorizationView,
}

pub struct GetAuthorizationUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
    companies: Arc<dyn AssistantCompanyDirectory>,
    multi_company: bool,
}

impl GetAuthorizationUseCase {
    pub fn new(
        assistant_repository: Arc<dyn AssistantRepository>,
        companies: Arc<dyn AssistantCompanyDirectory>,
        multi_company: bool,
    ) -> Self {
        Self {
            assistant_repository,
            companies,
            multi_company,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: GetAuthorizationRequest,
    ) -> Result<GetAuthorizationResponse, UseCaseError> {
        let user_id = caller.require_user()?;
        let authorization = self
            .assistant_repository
            .find_authorization(request.id)
            .await?
            .filter(|authorization| authorization.is_pending(Utc::now()))
            .ok_or(UseCaseError::NotFound("assistant_authorization"))?;
        let companies = self.companies.companies_of(user_id).await?;
        let params = authorization.params();
        let replaces = self
            .assistant_repository
            .find_replaceable(
                user_id,
                &params.client_id,
                &params.redirect_uri,
                &params.resource,
            )
            .await?
            .into_iter()
            .max_by_key(|connection| (connection.created_at, connection.id));
        let names = company_names(self.companies.as_ref(), replaces.as_ref()).await?;
        Ok(GetAuthorizationResponse {
            data: AuthorizationView {
                authorization,
                companies,
                multi_company: self.multi_company,
                replaces,
                names,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::ports::fakes::assistant_companies::FakeAssistantCompanyDirectory;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::{
        anonymous, assistant_company, pending_authorization, user_caller,
    };

    fn usecase(
        authorization: crate::enterprise::entities::assistant_authorization::AssistantAuthorization,
        user_id: Uuid,
        companies: Vec<AssistantCompany>,
    ) -> GetAuthorizationUseCase {
        GetAuthorizationUseCase::new(
            Arc::new(FakeAssistantRepository::with(
                vec![authorization],
                vec![],
                vec![],
            )),
            Arc::new(FakeAssistantCompanyDirectory::with(user_id, companies)),
            true,
        )
    }

    #[tokio::test]
    async fn shows_the_request_and_the_members_companies() {
        let user_id = Uuid::now_v7();
        let authorization = pending_authorization();
        let company = assistant_company(Uuid::now_v7(), false, true);

        let view = usecase(authorization.clone(), user_id, vec![company.clone()])
            .handle(
                &user_caller(user_id),
                GetAuthorizationRequest {
                    id: authorization.id(),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.authorization, authorization);
        assert_eq!(view.companies, [company]);
        assert!(view.multi_company);
        assert_eq!(view.replaces, None);
    }

    #[tokio::test]
    async fn an_unknown_or_decided_request_is_not_found() {
        let user_id = Uuid::now_v7();
        let mut decided = pending_authorization();
        decided.deny(user_id, Utc::now()).unwrap();
        let usecase = usecase(decided.clone(), user_id, vec![]);

        for id in [decided.id(), Uuid::now_v7()] {
            assert!(matches!(
                usecase
                    .handle(&user_caller(user_id), GetAuthorizationRequest { id })
                    .await,
                Err(UseCaseError::NotFound("assistant_authorization"))
            ));
        }
    }

    #[tokio::test]
    async fn needs_a_logged_in_user() {
        let authorization = pending_authorization();
        let usecase = usecase(authorization.clone(), Uuid::now_v7(), vec![]);

        assert!(matches!(
            usecase
                .handle(
                    &anonymous(),
                    GetAuthorizationRequest {
                        id: authorization.id()
                    }
                )
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
        assert!(matches!(
            usecase
                .handle(
                    &Caller::new(None, CallerKind::Integration(Uuid::now_v7())),
                    GetAuthorizationRequest {
                        id: authorization.id()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[tokio::test]
    async fn shows_the_active_companies_of_the_connection_the_consent_would_replace() {
        use crate::application::usecases::fixtures::{REDIRECT_URI, connection_in};
        use crate::enterprise::value_objects::assistant_scope::AssistantScope;

        let user_id = Uuid::now_v7();
        let (farm, gone) = (Uuid::now_v7(), Uuid::now_v7());
        let authorization = pending_authorization();
        let mut previous = connection_in(
            user_id,
            &[(farm, AssistantScope::Full), (gone, AssistantScope::Read)],
        );
        let gone_row = previous.companies[1].id;
        previous.remove_company(
            gone_row,
            None,
            crate::enterprise::entities::assistant_connection::CompanyRemovalReason::Owner,
            None,
            Utc::now(),
        );
        let other_redirect = AssistantConnection {
            id: Uuid::now_v7(),
            redirect_uri: Some(format!("{REDIRECT_URI}/other")),
            ..previous.clone()
        };
        let directory = FakeAssistantCompanyDirectory::with(user_id, vec![]);
        directory.name(farm, "Fazenda Boa Vista");
        let usecase = GetAuthorizationUseCase::new(
            Arc::new(FakeAssistantRepository::with(
                vec![authorization.clone()],
                vec![previous.clone(), other_redirect],
                vec![],
            )),
            Arc::new(directory),
            false,
        );

        let view = usecase
            .handle(
                &user_caller(user_id),
                GetAuthorizationRequest {
                    id: authorization.id(),
                },
            )
            .await
            .unwrap()
            .data;

        let replaces = view.replaces.unwrap();
        assert_eq!(replaces.id, previous.id);
        let active: Vec<Uuid> = replaces
            .active_companies()
            .map(|company| company.company_id)
            .collect();
        assert_eq!(active, [farm]);
        assert_eq!(
            view.names.get(&farm).map(String::as_str),
            Some("Fazenda Boa Vista")
        );
        assert!(!view.multi_company);
    }
}
