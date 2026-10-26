use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::ports::assistant_companies::{AssistantCompany, AssistantCompanyDirectory};
use crate::application::repositories::traits::assistant_repository::AssistantRepository;
use crate::enterprise::entities::assistant_authorization::AssistantAuthorization;

pub struct GetAuthorizationRequest {
    pub id: Uuid,
}

pub struct AuthorizationView {
    pub authorization: AssistantAuthorization,
    pub companies: Vec<AssistantCompany>,
}

pub struct GetAuthorizationResponse {
    pub data: AuthorizationView,
}

pub struct GetAuthorizationUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
    companies: Arc<dyn AssistantCompanyDirectory>,
}

impl GetAuthorizationUseCase {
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

        Ok(GetAuthorizationResponse {
            data: AuthorizationView {
                authorization,
                companies,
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
}
