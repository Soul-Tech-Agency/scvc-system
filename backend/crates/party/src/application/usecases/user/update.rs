use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};

use super::{PERSONAL_FIELDS, user_json};
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::enterprise::entities::user::User;

pub struct UpdateUserRequest {
    pub name: Option<String>,
}

pub struct UpdateUserResponse {
    pub data: User,
}

pub struct UpdateUserUseCase {
    user_repository: Arc<dyn UserRepository>,
}

impl UpdateUserUseCase {
    pub fn new(user_repository: Arc<dyn UserRepository>) -> Self {
        Self { user_repository }
    }

    pub async fn handle(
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
        let before = user_json(&user);

        if let Some(name) = &request.name {
            user.rename(name)?;
        }

        let after = user_json(&user);
        if before == after {
            return Ok(UpdateUserResponse { data: user });
        }

        let action = ActionPerformed::new(caller, "party.user.update", "user", user.id())
            .before(before)
            .after(after)
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]);
        self.user_repository.save(&user, &action).await?;

        Ok(UpdateUserResponse { data: user })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::fixtures::{ana, anonymous, user_caller};

    fn request(name: &str) -> UpdateUserRequest {
        UpdateUserRequest {
            name: Some(name.to_string()),
        }
    }

    #[tokio::test]
    async fn changes_the_name_and_audits_before_and_after() {
        let user = ana();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        let updated = UpdateUserUseCase::new(repository.clone())
            .handle(&user_caller(user.id()), request("Ana Maria"))
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "Ana Maria");
        assert_eq!(repository.stored(user.id()).unwrap().name(), "Ana Maria");
        let actions = repository.actions();
        assert_eq!(actions[0].action, "party.user.update");
        assert_eq!(actions[0].before.as_ref().unwrap()["name"], "Ana");
        assert_eq!(actions[0].after.as_ref().unwrap()["name"], "Ana Maria");
        assert_eq!(actions[0].subject_ids, [user.id()]);
    }

    #[tokio::test]
    async fn without_changes_writes_nothing() {
        let user = ana();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        UpdateUserUseCase::new(repository.clone())
            .handle(&user_caller(user.id()), UpdateUserRequest { name: None })
            .await
            .unwrap();

        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_empty_name() {
        let user = ana();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        assert!(matches!(
            UpdateUserUseCase::new(repository.clone())
                .handle(&user_caller(user.id()), request("  "))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "name",
                ..
            }))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_anonymous_caller() {
        let repository = Arc::new(FakeUserRepository::with(vec![ana()]));

        assert!(matches!(
            UpdateUserUseCase::new(repository)
                .handle(&anonymous(), request("Ana"))
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn trims_the_new_name() {
        let user = ana();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        let updated = UpdateUserUseCase::new(repository)
            .handle(&user_caller(user.id()), request("  Ana Maria  "))
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "Ana Maria");
    }

    #[tokio::test]
    async fn the_same_name_writes_nothing() {
        let user = ana();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        UpdateUserUseCase::new(repository.clone())
            .handle(&user_caller(user.id()), request("Ana"))
            .await
            .unwrap();

        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn never_touches_the_email_the_phone_or_the_document() {
        let user = ana();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        UpdateUserUseCase::new(repository.clone())
            .handle(&user_caller(user.id()), request("Ana Maria"))
            .await
            .unwrap();

        let stored = repository.stored(user.id()).unwrap();
        assert_eq!(stored.email(), user.email());
        assert_eq!(stored.phone(), user.phone());
        assert_eq!(stored.document(), user.document());
        assert_eq!(stored.confirmed_at(), user.confirmed_at());
    }

    #[tokio::test]
    async fn a_removed_user_is_not_found() {
        let mut gone = ana();
        gone.remove();
        let repository = Arc::new(FakeUserRepository::with(vec![gone.clone()]));

        assert!(matches!(
            UpdateUserUseCase::new(repository)
                .handle(&user_caller(gone.id()), request("Ana Maria"))
                .await,
            Err(UseCaseError::NotFound("user"))
        ));
    }

    #[tokio::test]
    async fn the_audit_record_has_no_company_and_publishes_no_event() {
        let user = ana();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        UpdateUserUseCase::new(repository.clone())
            .handle(&user_caller(user.id()), request("Ana Maria"))
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.company_id, None);
        assert_eq!(
            action.personal_fields,
            ["/name", "/email", "/phone", "/document"]
        );
        assert!(repository.events().is_empty());
    }
}
