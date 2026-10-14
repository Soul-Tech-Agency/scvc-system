use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, require_system, user_json};
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::enterprise::entities::user::User;

pub struct ConfirmUserRequest {
    pub user_id: Uuid,
    pub confirmed_at: DateTime<Utc>,
    pub inbox: InboxEntry,
}

pub struct ConfirmUserResponse {
    pub data: Option<User>,
}

pub struct ConfirmUserUseCase {
    user_repository: Arc<dyn UserRepository>,
}

impl ConfirmUserUseCase {
    pub fn new(user_repository: Arc<dyn UserRepository>) -> Self {
        Self { user_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: ConfirmUserRequest,
    ) -> Result<ConfirmUserResponse, UseCaseError> {
        require_system(caller)?;

        let user = self.user_repository.find_by_id(request.user_id).await?;
        let Some(mut user) = user.filter(|user| !user.is_confirmed()) else {
            self.user_repository.record_inbox(&request.inbox).await?;
            return Ok(ConfirmUserResponse { data: None });
        };

        let before = user_json(&user);
        user.confirm(request.confirmed_at);
        let action = ActionPerformed::new(caller, "party.user.confirm", "user", user.id())
            .before(before)
            .after(user_json(&user))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]);

        let confirmed = self
            .user_repository
            .confirm(&user, &action, &request.inbox)
            .await?;

        Ok(ConfirmUserResponse {
            data: confirmed.then_some(user),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::fixtures::{ana, unconfirmed_user, user_caller};

    fn request(user_id: Uuid) -> ConfirmUserRequest {
        ConfirmUserRequest {
            user_id,
            confirmed_at: Utc::now(),
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "party.UserConfirmed",
            },
        }
    }

    fn pending() -> User {
        unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725")
    }

    #[tokio::test]
    async fn sets_confirmed_at_and_records_the_inbox_entry() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let request = request(user.id());
        let (at, inbox) = (request.confirmed_at, request.inbox);

        let confirmed = ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(confirmed.confirmed_at(), Some(at));
        assert_eq!(
            repository.stored(user.id()).unwrap().confirmed_at(),
            Some(at)
        );
        assert_eq!(repository.inbox(), [inbox]);
        assert_eq!(repository.actions()[0].action, "party.user.confirm");
        assert_eq!(repository.actions()[0].subject_ids, [user.id()]);
    }

    #[tokio::test]
    async fn the_same_event_twice_confirms_once() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let usecase = ConfirmUserUseCase::new(repository.clone());
        let first = request(user.id());
        let again = ConfirmUserRequest {
            user_id: first.user_id,
            confirmed_at: first.confirmed_at + chrono::Duration::minutes(1),
            inbox: first.inbox,
        };

        usecase.handle(&Caller::system(None), first).await.unwrap();
        let response = usecase.handle(&Caller::system(None), again).await.unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn an_already_confirmed_user_only_records_the_inbox_entry() {
        let user = ana();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let request = request(user.id());
        let inbox = request.inbox;

        let response = ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(repository.actions().is_empty());
        assert_eq!(repository.inbox(), [inbox]);
    }

    #[tokio::test]
    async fn an_unknown_user_only_records_the_inbox_entry() {
        let repository = Arc::new(FakeUserRepository::default());
        let request = request(Uuid::now_v7());
        let inbox = request.inbox;

        let response = ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.inbox(), [inbox]);
    }

    #[tokio::test]
    async fn only_system_can_confirm() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        assert!(matches!(
            ConfirmUserUseCase::new(repository.clone())
                .handle(&user_caller(user.id()), request(user.id()))
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(!repository.stored(user.id()).unwrap().is_confirmed());
    }

    #[tokio::test]
    async fn a_removed_user_only_records_the_inbox_entry() {
        let mut gone = pending();
        gone.remove();
        let repository = Arc::new(FakeUserRepository::with(vec![gone.clone()]));
        let request = request(gone.id());
        let inbox = request.inbox;

        let response = ConfirmUserUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(!repository.stored(gone.id()).unwrap().is_confirmed());
        assert_eq!(repository.inbox(), [inbox]);
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn another_event_for_a_confirmed_user_changes_nothing() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let usecase = ConfirmUserUseCase::new(repository.clone());
        let first = request(user.id());
        let first_at = first.confirmed_at;
        usecase.handle(&Caller::system(None), first).await.unwrap();

        let response = usecase
            .handle(&Caller::system(None), request(user.id()))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(
            repository.stored(user.id()).unwrap().confirmed_at(),
            Some(first_at)
        );
        assert_eq!(repository.actions().len(), 1);
        assert_eq!(repository.inbox().len(), 2);
    }

    #[tokio::test]
    async fn audits_the_confirmation_as_the_system_with_the_user_as_subject() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        ConfirmUserUseCase::new(repository.clone())
            .handle(
                &Caller::system(Some(uuid::Uuid::now_v7())),
                request(user.id()),
            )
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.actor, shared_kernel::CallerKind::System);
        assert!(action.before.as_ref().unwrap()["confirmed_at"].is_null());
        assert!(!action.after.as_ref().unwrap()["confirmed_at"].is_null());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn an_anonymous_caller_cannot_confirm() {
        let user = pending();
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));

        assert!(matches!(
            ConfirmUserUseCase::new(repository.clone())
                .handle(
                    &crate::application::usecases::fixtures::anonymous(),
                    request(user.id())
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(repository.inbox().is_empty());
    }
}
