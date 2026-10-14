use std::sync::Arc;

use shared_kernel::{Caller, UseCaseError};

use crate::application::repositories::traits::user_repository::UserRepository;
use crate::enterprise::entities::user::User;

pub struct GetUserRequest;

pub struct GetUserResponse {
    pub data: User,
}

pub struct GetUserUseCase {
    user_repository: Arc<dyn UserRepository>,
}

impl GetUserUseCase {
    pub fn new(user_repository: Arc<dyn UserRepository>) -> Self {
        Self { user_repository }
    }

    pub async fn handle(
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

        Ok(GetUserResponse { data: user })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::fixtures::{ana, anonymous, user_caller};

    #[tokio::test]
    async fn returns_the_callers_own_user() {
        let user = ana();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        let response = GetUserUseCase::new(repository)
            .handle(&user_caller(user.id()), GetUserRequest)
            .await
            .unwrap();

        assert_eq!(response.data, user);
    }

    #[tokio::test]
    async fn rejects_an_anonymous_caller() {
        let repository = Arc::new(FakeUserRepository::with(vec![ana()]));

        assert!(matches!(
            GetUserUseCase::new(repository)
                .handle(&anonymous(), GetUserRequest)
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn a_removed_user_is_not_found() {
        let mut user = ana();
        user.remove();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        assert!(matches!(
            GetUserUseCase::new(repository)
                .handle(&user_caller(user.id()), GetUserRequest)
                .await,
            Err(UseCaseError::NotFound("user"))
        ));
    }

    #[tokio::test]
    async fn returns_only_the_callers_user_among_many() {
        let (first, second) = (ana(), crate::application::usecases::fixtures::bruno());
        let repository = Arc::new(FakeUserRepository::with(vec![
            first.clone(),
            second.clone(),
        ]));

        let response = GetUserUseCase::new(repository)
            .handle(&user_caller(second.id()), GetUserRequest)
            .await
            .unwrap();

        assert_eq!(response.data, second);
    }

    #[tokio::test]
    async fn an_integration_key_is_not_a_user() {
        let repository = Arc::new(FakeUserRepository::with(vec![ana()]));
        let key = Caller::new(
            None,
            shared_kernel::CallerKind::Integration(uuid::Uuid::now_v7()),
        );

        assert!(matches!(
            GetUserUseCase::new(repository)
                .handle(&key, GetUserRequest)
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }
}
