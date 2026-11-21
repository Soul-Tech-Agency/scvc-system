use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, snapshot};
use crate::application::repositories::UserRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::User;

pub(crate) struct ConfirmUserRequest {
    pub(crate) user_id: Uuid,
    pub(crate) inbox: InboxEntry,
}

pub(crate) struct ConfirmUserResponse {
    pub(crate) data: Option<User>,
}

pub(crate) struct ConfirmUserUseCase {
    user_repository: Arc<dyn UserRepository>,
}

impl ConfirmUserUseCase {
    pub(crate) fn new(user_repository: Arc<dyn UserRepository>) -> Self {
        Self { user_repository }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: ConfirmUserRequest,
    ) -> Result<ConfirmUserResponse, UseCaseError> {
        require_system(caller)?;

        let Some(mut user) = self
            .user_repository
            .find_by_id(request.user_id)
            .await?
            .filter(|user| !user.is_confirmed())
        else {
            self.user_repository.record_inbox(&request.inbox).await?;
            return Ok(ConfirmUserResponse { data: None });
        };

        let before = snapshot(&user);
        user.confirm(Utc::now());
        let action = ActionPerformed::new(caller, "party.user.confirm", "user", user.id())
            .before(before)
            .after(snapshot(&user))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]);
        self.user_repository
            .confirm(&user, &request.inbox, &action)
            .await?;

        Ok(ConfirmUserResponse { data: Some(user) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, user_caller};
    use crate::enterprise::entities::user::tests::user;

    fn request(user_id: Uuid) -> ConfirmUserRequest {
        ConfirmUserRequest {
            user_id,
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "party.UserConfirmed",
            },
        }
    }

    #[tokio::test]
    async fn sets_confirmed_at() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = ConfirmUserUseCase::new(fake.clone());

        usecase
            .handle(&Caller::system(None), request(user.id()))
            .await
            .unwrap();

        assert!(fake.user(user.id()).unwrap().is_confirmed());
        assert_eq!(fake.actions()[0].action, "party.user.confirm");
        assert_eq!(fake.state().inbox.len(), 1);
    }

    #[tokio::test]
    async fn the_same_event_twice_writes_once() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = ConfirmUserUseCase::new(fake.clone());
        let first = request(user.id());
        let again = ConfirmUserRequest {
            user_id: first.user_id,
            inbox: first.inbox.clone(),
        };

        usecase.handle(&Caller::system(None), first).await.unwrap();
        usecase.handle(&Caller::system(None), again).await.unwrap();

        assert_eq!(fake.actions().len(), 1);
        assert_eq!(fake.state().inbox.len(), 1);
    }

    #[tokio::test]
    async fn an_unknown_user_records_only_the_inbox() {
        let fake = FakeParty::new();
        let usecase = ConfirmUserUseCase::new(fake.clone());

        let response = usecase
            .handle(&Caller::system(None), request(Uuid::now_v7()))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(fake.actions().is_empty());
        assert_eq!(fake.state().inbox.len(), 1);
    }

    #[tokio::test]
    async fn only_system_can_confirm() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let usecase = ConfirmUserUseCase::new(fake.clone());

        let result = usecase
            .handle(&user_caller(user.id()), request(user.id()))
            .await;

        assert!(is_forbidden(&result));
        assert!(!fake.user(user.id()).unwrap().is_confirmed());
    }
}
