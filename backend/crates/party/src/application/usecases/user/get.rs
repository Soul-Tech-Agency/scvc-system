use std::sync::Arc;

use shared_kernel::{Caller, UseCaseError};

use crate::application::repositories::UserRepository;
use crate::enterprise::entities::User;

pub(crate) struct GetUserRequest;

pub(crate) struct GetUserResponse {
    pub(crate) data: User,
}

pub(crate) struct GetUserUseCase {
    user_repository: Arc<dyn UserRepository>,
}

impl GetUserUseCase {
    pub(crate) fn new(user_repository: Arc<dyn UserRepository>) -> Self {
        Self { user_repository }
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

        Ok(GetUserResponse { data: user })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{anonymous, is_not_found, user_caller};
    use crate::enterprise::entities::user::tests::user;

    #[tokio::test]
    async fn returns_the_callers_user() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = GetUserUseCase::new(fake);

        let found = usecase
            .handle(&user_caller(user.id()), GetUserRequest)
            .await
            .unwrap();

        assert_eq!(found.data, user);
    }

    #[tokio::test]
    async fn rejects_an_anonymous_caller() {
        let usecase = GetUserUseCase::new(FakeParty::new());

        let result = usecase.handle(&anonymous(), GetUserRequest).await;

        assert!(matches!(result, Err(UseCaseError::Unauthenticated)));
    }

    #[tokio::test]
    async fn a_removed_user_is_not_found() {
        let fake = FakeParty::new();
        let mut user = user();
        user.remove(chrono::Utc::now());
        fake.add_user(user.clone());
        let usecase = GetUserUseCase::new(fake);

        let result = usecase
            .handle(&user_caller(user.id()), GetUserRequest)
            .await;

        assert!(is_not_found(&result));
    }
}
