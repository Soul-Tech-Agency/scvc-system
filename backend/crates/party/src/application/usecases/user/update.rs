use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};

use super::{PERSONAL_FIELDS, snapshot};
use crate::application::repositories::UserRepository;
use crate::enterprise::entities::User;

pub(crate) struct UpdateUserRequest {
    pub(crate) name: Option<String>,
}

pub(crate) struct UpdateUserResponse {
    pub(crate) data: User,
}

pub(crate) struct UpdateUserUseCase {
    user_repository: Arc<dyn UserRepository>,
}

impl UpdateUserUseCase {
    pub(crate) fn new(user_repository: Arc<dyn UserRepository>) -> Self {
        Self { user_repository }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: UpdateUserRequest,
    ) -> Result<UpdateUserResponse, UseCaseError> {
        let user_id = caller.require_user()?;

        let mut user = self
            .user_repository
            .find_by_id(user_id)
            .await?
            .ok_or(UseCaseError::NotFound("user"))?;
        let before = user.clone();

        if let Some(name) = request.name {
            user.rename(&name)?;
        }
        if user == before {
            return Ok(UpdateUserResponse { data: user });
        }

        let action = ActionPerformed::new(caller, "party.user.update", "user", user.id())
            .before(snapshot(&before))
            .after(snapshot(&user))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]);
        self.user_repository.update(&user, &action).await?;

        Ok(UpdateUserResponse { data: user })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::user_caller;
    use crate::enterprise::entities::user::tests::user;

    #[tokio::test]
    async fn changes_the_name() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = UpdateUserUseCase::new(fake.clone());

        let updated = usecase
            .handle(
                &user_caller(user.id()),
                UpdateUserRequest {
                    name: Some("Ana Souza".into()),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "Ana Souza");
        assert_eq!(fake.user(user.id()).unwrap().name(), "Ana Souza");
        assert_eq!(fake.actions()[0].action, "party.user.update");
    }

    #[tokio::test]
    async fn rejects_an_empty_name() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = UpdateUserUseCase::new(fake.clone());

        let result = usecase
            .handle(
                &user_caller(user.id()),
                UpdateUserRequest {
                    name: Some(" ".into()),
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Domain(_))));
        assert!(fake.actions().is_empty());
    }

    #[tokio::test]
    async fn nothing_to_change_writes_nothing() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = UpdateUserUseCase::new(fake.clone());

        usecase
            .handle(&user_caller(user.id()), UpdateUserRequest { name: None })
            .await
            .unwrap();

        assert!(fake.actions().is_empty());
    }
}
