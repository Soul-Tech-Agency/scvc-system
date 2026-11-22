use std::sync::Arc;

use shared_kernel::{Caller, UseCaseError};

use crate::application::repositories::{UserPurgeRequestRepository, UserRepository};
use crate::enterprise::entities::{User, UserPurgeRequest};
use crate::enterprise::value_objects::UserPurgeStatus;

pub(crate) struct GetUserRequest;

pub(crate) struct GetUserResponse {
    pub(crate) data: User,
    pub(crate) purge_request: Option<UserPurgeRequest>,
}

pub(crate) struct GetUserUseCase {
    user_repository: Arc<dyn UserRepository>,
    purge_request_repository: Arc<dyn UserPurgeRequestRepository>,
}

impl GetUserUseCase {
    pub(crate) fn new(
        user_repository: Arc<dyn UserRepository>,
        purge_request_repository: Arc<dyn UserPurgeRequestRepository>,
    ) -> Self {
        Self {
            user_repository,
            purge_request_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        _request: GetUserRequest,
    ) -> Result<GetUserResponse, UseCaseError> {
        let user_id = caller.require_user()?;

        let user = self
            .user_repository
            .find_by_id(user_id)
            .await?
            .ok_or(UseCaseError::NotFound("user"))?;
        let purge_request = self
            .purge_request_repository
            .find_open(user_id)
            .await?
            .filter(|request| request.status() == UserPurgeStatus::Scheduled);

        Ok(GetUserResponse {
            data: user,
            purge_request,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{anonymous, is_not_found, user_caller};
    use crate::enterprise::entities::user::tests::user;
    use crate::enterprise::entities::user_purge_request::tests::scheduled;

    #[tokio::test]
    async fn returns_the_callers_user() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = GetUserUseCase::new(fake.clone(), fake);

        let found = usecase
            .handle(&user_caller(user.id()), GetUserRequest)
            .await
            .unwrap();

        assert_eq!(found.data, user);
        assert!(found.purge_request.is_none());
    }

    #[tokio::test]
    async fn returns_the_scheduled_purge_request() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let request = scheduled(user.id(), chrono::Utc::now() + chrono::Duration::hours(5));
        fake.add_purge_request(request.clone());
        let usecase = GetUserUseCase::new(fake.clone(), fake);

        let found = usecase
            .handle(&user_caller(user.id()), GetUserRequest)
            .await
            .unwrap();

        assert_eq!(found.purge_request, Some(request));
    }

    #[tokio::test]
    async fn omits_a_purge_request_still_awaiting_the_code() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        fake.add_purge_request(UserPurgeRequest::new(
            user.id(),
            shared_kernel::value_objects::Channel::Email,
        ));
        let usecase = GetUserUseCase::new(fake.clone(), fake);

        let found = usecase
            .handle(&user_caller(user.id()), GetUserRequest)
            .await
            .unwrap();

        assert!(found.purge_request.is_none());
    }

    #[tokio::test]
    async fn rejects_an_anonymous_caller() {
        let usecase = GetUserUseCase::new(FakeParty::new(), FakeParty::new());

        let result = usecase.handle(&anonymous(), GetUserRequest).await;

        assert!(matches!(result, Err(UseCaseError::Unauthenticated)));
    }

    #[tokio::test]
    async fn a_removed_user_is_not_found() {
        let fake = FakeParty::new();
        let mut user = user();
        user.remove(chrono::Utc::now());
        fake.add_user(user.clone());
        let usecase = GetUserUseCase::new(fake.clone(), fake);

        let result = usecase
            .handle(&user_caller(user.id()), GetUserRequest)
            .await;

        assert!(is_not_found(&result));
    }
}
