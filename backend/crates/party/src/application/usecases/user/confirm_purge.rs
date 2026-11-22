use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::purge_request_snapshot;
use crate::application::repositories::UserPurgeRequestRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::UserPurgeRequest;
use crate::enterprise::value_objects::UserPurgeStatus;

pub(crate) struct ConfirmUserPurgeRequest {
    pub(crate) purge_request_id: Uuid,
    pub(crate) user_id: Uuid,
    pub(crate) confirmed_at: DateTime<Utc>,
    pub(crate) inbox: InboxEntry,
}

pub(crate) struct ConfirmUserPurgeResponse {
    pub(crate) data: Option<UserPurgeRequest>,
}

pub(crate) struct ConfirmUserPurgeUseCase {
    purge_request_repository: Arc<dyn UserPurgeRequestRepository>,
}

impl ConfirmUserPurgeUseCase {
    pub(crate) fn new(purge_request_repository: Arc<dyn UserPurgeRequestRepository>) -> Self {
        Self {
            purge_request_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: ConfirmUserPurgeRequest,
    ) -> Result<ConfirmUserPurgeResponse, UseCaseError> {
        require_system(caller)?;

        let found = self
            .purge_request_repository
            .find_by_id(request.purge_request_id)
            .await?
            .filter(|found| {
                found.user_id() == request.user_id
                    && found.status() == UserPurgeStatus::AwaitingCode
            });
        let Some(mut purge_request) = found else {
            self.purge_request_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(ConfirmUserPurgeResponse { data: None });
        };

        let before = purge_request_snapshot(&purge_request);
        purge_request.schedule(request.confirmed_at);
        let action = ActionPerformed::new(
            caller,
            "party.user_purge_request.confirm",
            "user_purge_request",
            purge_request.id(),
        )
        .before(before)
        .after(purge_request_snapshot(&purge_request))
        .subject_ids([purge_request.user_id()]);
        let updated = self
            .purge_request_repository
            .update(
                &purge_request,
                UserPurgeStatus::AwaitingCode,
                &action,
                Some(&request.inbox),
            )
            .await?;

        Ok(ConfirmUserPurgeResponse {
            data: updated.then_some(purge_request),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, SubsecRound};
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, user_caller};
    use crate::enterprise::entities::user_purge_request::tests::scheduled;

    fn request(purge_request: &UserPurgeRequest, user_id: Uuid) -> ConfirmUserPurgeRequest {
        ConfirmUserPurgeRequest {
            purge_request_id: purge_request.id(),
            user_id,
            confirmed_at: Utc::now().trunc_subsecs(6),
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "party.UserPurgeConfirmed",
            },
        }
    }

    #[tokio::test]
    async fn schedules_the_purge_24_hours_after_the_confirmation() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let awaiting = UserPurgeRequest::new(user_id, Channel::Email);
        fake.add_purge_request(awaiting.clone());
        let usecase = ConfirmUserPurgeUseCase::new(fake.clone());
        let request = request(&awaiting, user_id);
        let confirmed_at = request.confirmed_at;

        let response = usecase
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        let stored = fake.purge_request(awaiting.id()).unwrap();
        assert_eq!(response.data, Some(stored.clone()));
        assert_eq!(stored.status(), UserPurgeStatus::Scheduled);
        assert_eq!(stored.purge_at(), Some(confirmed_at + Duration::hours(24)));
        let action = &fake.actions()[0];
        assert_eq!(action.action, "party.user_purge_request.confirm");
        assert_eq!(action.subject_ids, vec![user_id]);
    }

    #[tokio::test]
    async fn schedules_once_per_event() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let awaiting = UserPurgeRequest::new(user_id, Channel::Email);
        fake.add_purge_request(awaiting.clone());
        let usecase = ConfirmUserPurgeUseCase::new(fake.clone());
        let first = request(&awaiting, user_id);
        let again = ConfirmUserPurgeRequest {
            purge_request_id: first.purge_request_id,
            user_id,
            confirmed_at: first.confirmed_at,
            inbox: first.inbox.clone(),
        };

        usecase.handle(&Caller::system(None), first).await.unwrap();
        let response = usecase.handle(&Caller::system(None), again).await.unwrap();

        assert!(response.data.is_none());
        assert_eq!(fake.actions().len(), 1);
    }

    #[tokio::test]
    async fn records_only_the_inbox_for_a_request_no_longer_awaiting_the_code() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let mut canceled = UserPurgeRequest::new(user_id, Channel::Email);
        canceled.cancel();
        fake.add_purge_request(canceled.clone());
        let usecase = ConfirmUserPurgeUseCase::new(fake.clone());
        let request = request(&canceled, user_id);
        let inbox = request.inbox.clone();

        let response = usecase
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(
            fake.purge_request(canceled.id()).unwrap().status(),
            UserPurgeStatus::Canceled
        );
        assert!(fake.actions().is_empty());
        assert!(fake.state().inbox.contains(&inbox));
    }

    #[tokio::test]
    async fn does_not_reschedule_a_scheduled_request() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let purge_at = Utc::now() + Duration::hours(3);
        let request_scheduled = scheduled(user_id, purge_at);
        fake.add_purge_request(request_scheduled.clone());
        let usecase = ConfirmUserPurgeUseCase::new(fake.clone());

        usecase
            .handle(&Caller::system(None), request(&request_scheduled, user_id))
            .await
            .unwrap();

        assert_eq!(
            fake.purge_request(request_scheduled.id()).unwrap(),
            request_scheduled
        );
    }

    #[tokio::test]
    async fn records_only_the_inbox_for_another_users_request() {
        let fake = FakeParty::new();
        let awaiting = UserPurgeRequest::new(Uuid::now_v7(), Channel::Email);
        fake.add_purge_request(awaiting.clone());
        let usecase = ConfirmUserPurgeUseCase::new(fake.clone());

        let response = usecase
            .handle(&Caller::system(None), request(&awaiting, Uuid::now_v7()))
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(
            fake.purge_request(awaiting.id()).unwrap().status(),
            UserPurgeStatus::AwaitingCode
        );
    }

    #[tokio::test]
    async fn records_only_the_inbox_for_an_unknown_request() {
        let fake = FakeParty::new();
        let usecase = ConfirmUserPurgeUseCase::new(fake.clone());
        let unknown = UserPurgeRequest::new(Uuid::now_v7(), Channel::Email);
        let request = request(&unknown, unknown.user_id());
        let inbox = request.inbox.clone();

        let response = usecase
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert!(fake.state().inbox.contains(&inbox));
    }

    #[tokio::test]
    async fn rejects_a_caller_that_is_not_the_system() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let awaiting = UserPurgeRequest::new(user_id, Channel::Email);
        let usecase = ConfirmUserPurgeUseCase::new(fake);

        let result = usecase
            .handle(&user_caller(user_id), request(&awaiting, user_id))
            .await;

        assert!(is_forbidden(&result));
    }
}
