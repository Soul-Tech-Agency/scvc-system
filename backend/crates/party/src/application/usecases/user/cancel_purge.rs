use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};

use super::purge_request_snapshot;
use crate::application::repositories::UserPurgeRequestRepository;
use crate::enterprise::entities::UserPurgeRequest;

pub(crate) struct CancelUserPurgeRequest;

pub(crate) struct CancelUserPurgeResponse {
    pub(crate) data: UserPurgeRequest,
}

pub(crate) struct CancelUserPurgeUseCase {
    purge_request_repository: Arc<dyn UserPurgeRequestRepository>,
}

impl CancelUserPurgeUseCase {
    pub(crate) fn new(purge_request_repository: Arc<dyn UserPurgeRequestRepository>) -> Self {
        Self {
            purge_request_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        _request: CancelUserPurgeRequest,
    ) -> Result<CancelUserPurgeResponse, UseCaseError> {
        let user_id = caller.require_user()?;

        let mut purge_request = self
            .purge_request_repository
            .find_open(user_id)
            .await?
            .ok_or(UseCaseError::NotFound("user_purge_request"))?;
        let before = purge_request_snapshot(&purge_request);
        let from = purge_request.status();
        purge_request.cancel();

        let action = ActionPerformed::new(
            caller,
            "party.user_purge_request.cancel",
            "user_purge_request",
            purge_request.id(),
        )
        .before(before)
        .after(purge_request_snapshot(&purge_request))
        .subject_ids([user_id]);
        self.purge_request_repository
            .update(&purge_request, from, &action, None)
            .await?;

        Ok(CancelUserPurgeResponse {
            data: purge_request,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{anonymous, is_not_found, user_caller};
    use crate::enterprise::entities::user_purge_request::tests::scheduled;
    use crate::enterprise::value_objects::UserPurgeStatus;

    #[tokio::test]
    async fn cancels_a_scheduled_purge() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let request = scheduled(user_id, Utc::now());
        fake.add_purge_request(request.clone());
        let usecase = CancelUserPurgeUseCase::new(fake.clone());

        let response = usecase
            .handle(&user_caller(user_id), CancelUserPurgeRequest)
            .await
            .unwrap();

        assert_eq!(response.data.status(), UserPurgeStatus::Canceled);
        assert_eq!(
            fake.purge_request(request.id()).unwrap().status(),
            UserPurgeStatus::Canceled
        );
    }

    #[tokio::test]
    async fn cancels_a_request_still_awaiting_the_code() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let request = UserPurgeRequest::new(user_id, Channel::Email);
        fake.add_purge_request(request.clone());
        let usecase = CancelUserPurgeUseCase::new(fake.clone());

        usecase
            .handle(&user_caller(user_id), CancelUserPurgeRequest)
            .await
            .unwrap();

        assert_eq!(
            fake.purge_request(request.id()).unwrap().status(),
            UserPurgeStatus::Canceled
        );
    }

    #[tokio::test]
    async fn records_the_cancel_action_without_publishing() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        fake.add_purge_request(scheduled(user_id, Utc::now()));
        let usecase = CancelUserPurgeUseCase::new(fake.clone());

        usecase
            .handle(&user_caller(user_id), CancelUserPurgeRequest)
            .await
            .unwrap();

        let action = &fake.actions()[0];
        assert_eq!(action.action, "party.user_purge_request.cancel");
        assert_eq!(action.subject_ids, vec![user_id]);
        assert!(fake.events().is_empty());
    }

    #[tokio::test]
    async fn without_an_open_request_is_not_found() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let mut canceled = UserPurgeRequest::new(user_id, Channel::Email);
        canceled.cancel();
        fake.add_purge_request(canceled);
        let usecase = CancelUserPurgeUseCase::new(fake.clone());

        let result = usecase
            .handle(&user_caller(user_id), CancelUserPurgeRequest)
            .await;

        assert!(is_not_found(&result));
    }

    #[tokio::test]
    async fn never_cancels_another_users_request() {
        let fake = FakeParty::new();
        let request = scheduled(Uuid::now_v7(), Utc::now());
        fake.add_purge_request(request.clone());
        let usecase = CancelUserPurgeUseCase::new(fake.clone());

        let result = usecase
            .handle(&user_caller(Uuid::now_v7()), CancelUserPurgeRequest)
            .await;

        assert!(is_not_found(&result));
        assert_eq!(
            fake.purge_request(request.id()).unwrap().status(),
            UserPurgeStatus::Scheduled
        );
    }

    #[tokio::test]
    async fn rejects_an_anonymous_caller() {
        let usecase = CancelUserPurgeUseCase::new(FakeParty::new());

        let result = usecase.handle(&anonymous(), CancelUserPurgeRequest).await;

        assert!(matches!(result, Err(UseCaseError::Unauthenticated)));
    }
}
