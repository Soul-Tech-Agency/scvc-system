use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, DomainError, UseCaseError};

use super::purge::{PurgeUserRequest, PurgeUserUseCase};
use super::purge_request_snapshot;
use crate::application::repositories::UserPurgeRequestRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::UserPurgeRequest;
use crate::enterprise::value_objects::UserPurgeStatus;

pub struct StartScheduledUserPurgesRequest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartScheduledUserPurgesResponse {
    pub purged: u64,
    pub canceled: u64,
}

pub struct StartScheduledUserPurgesUseCase {
    purge_request_repository: Arc<dyn UserPurgeRequestRepository>,
    purge_user: PurgeUserUseCase,
}

impl StartScheduledUserPurgesUseCase {
    pub(crate) fn new(
        purge_request_repository: Arc<dyn UserPurgeRequestRepository>,
        purge_user: PurgeUserUseCase,
    ) -> Self {
        Self {
            purge_request_repository,
            purge_user,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: StartScheduledUserPurgesRequest,
    ) -> Result<StartScheduledUserPurgesResponse, UseCaseError> {
        require_system(caller)?;

        let due = self.purge_request_repository.find_due(Utc::now()).await?;

        let mut purged = 0;
        let mut canceled = 0;
        for purge_request in due {
            let result = self
                .purge_user
                .handle(
                    caller,
                    PurgeUserRequest {
                        purge_request_id: purge_request.id(),
                    },
                )
                .await;
            match result {
                Ok(response) => {
                    tracing::debug!(user_id = %response.data.id(), "user purged");
                    purged += 1;
                }
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "sole_owner", ..
                })) => match self.cancel(caller, purge_request).await {
                    Ok(()) => canceled += 1,
                    Err(error) => {
                        tracing::error!(error = %error, "failed to cancel a scheduled user purge");
                    }
                },
                Err(error) => {
                    tracing::error!(
                        purge_request_id = %purge_request.id(),
                        error = %error,
                        "failed to purge a user"
                    );
                }
            }
        }

        Ok(StartScheduledUserPurgesResponse { purged, canceled })
    }

    async fn cancel(
        &self,
        caller: &Caller,
        mut purge_request: UserPurgeRequest,
    ) -> Result<(), UseCaseError> {
        let before = purge_request_snapshot(&purge_request);
        purge_request.cancel();
        let action = ActionPerformed::new(
            caller,
            "party.user_purge_request.cancel",
            "user_purge_request",
            purge_request.id(),
        )
        .before(before)
        .after(purge_request_snapshot(&purge_request))
        .subject_ids([purge_request.user_id()]);
        self.purge_request_repository
            .update(&purge_request, UserPurgeStatus::Scheduled, &action, None)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::events::UserPurged;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, user_caller};
    use crate::enterprise::entities::company::tests::company;
    use crate::enterprise::entities::user::tests::{user, user_with};
    use crate::enterprise::entities::user_purge_request::tests::scheduled;

    fn usecase(fake: &Arc<FakeParty>) -> StartScheduledUserPurgesUseCase {
        StartScheduledUserPurgesUseCase::new(
            fake.clone(),
            PurgeUserUseCase::new(fake.clone(), fake.clone(), fake.clone()),
        )
    }

    async fn run(fake: &Arc<FakeParty>) -> StartScheduledUserPurgesResponse {
        usecase(fake)
            .handle(&Caller::system(None), StartScheduledUserPurgesRequest)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn purges_the_users_whose_24_hours_have_passed() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let request = scheduled(user.id(), Utc::now() - Duration::minutes(1));
        fake.add_purge_request(request.clone());

        let response = run(&fake).await;

        assert_eq!(
            response,
            StartScheduledUserPurgesResponse {
                purged: 1,
                canceled: 0
            }
        );
        assert!(fake.user(user.id()).is_none());
        assert!(fake.purge_request(request.id()).is_none());
        assert_eq!(
            fake.events()[0].decode::<UserPurged>().unwrap().user_id,
            user.id()
        );
    }

    #[tokio::test]
    async fn leaves_the_requests_still_within_the_24_hours() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let request = scheduled(user.id(), Utc::now() + Duration::hours(2));
        fake.add_purge_request(request.clone());

        let response = run(&fake).await;

        assert_eq!(
            response,
            StartScheduledUserPurgesResponse {
                purged: 0,
                canceled: 0
            }
        );
        assert!(fake.user(user.id()).is_some());
        assert_eq!(fake.purge_request(request.id()), Some(request));
    }

    #[tokio::test]
    async fn cancels_the_request_of_a_user_now_sole_owner() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        fake.add_company(company(user.id()));
        let request = scheduled(user.id(), Utc::now() - Duration::minutes(1));
        fake.add_purge_request(request.clone());

        let response = run(&fake).await;

        assert_eq!(
            response,
            StartScheduledUserPurgesResponse {
                purged: 0,
                canceled: 1
            }
        );
        assert!(fake.user(user.id()).is_some());
        assert_eq!(
            fake.purge_request(request.id()).unwrap().status(),
            UserPurgeStatus::Canceled
        );
        let action = &fake.actions()[0];
        assert_eq!(action.action, "party.user_purge_request.cancel");
        assert_eq!(action.subject_ids, vec![user.id()]);
        assert!(fake.events().is_empty());
    }

    #[tokio::test]
    async fn purges_a_user_removed_while_the_purge_was_scheduled() {
        let fake = FakeParty::new();
        let mut user = user();
        user.remove(Utc::now());
        fake.add_user(user.clone());
        let request = scheduled(user.id(), Utc::now() - Duration::minutes(1));
        fake.add_purge_request(request.clone());

        let response = run(&fake).await;

        assert_eq!(
            response,
            StartScheduledUserPurgesResponse {
                purged: 1,
                canceled: 0
            }
        );
        assert!(fake.user(user.id()).is_none());
        assert!(fake.purge_request(request.id()).is_none());
    }

    #[tokio::test]
    async fn one_user_does_not_stop_the_others() {
        let fake = FakeParty::new();
        let owner = user();
        let other = user_with("bia@example.com", "+5514988888888", "11144477735");
        fake.add_user(owner.clone());
        fake.add_user(other.clone());
        fake.add_company(company(owner.id()));
        fake.add_purge_request(scheduled(owner.id(), Utc::now() - Duration::minutes(2)));
        fake.add_purge_request(scheduled(other.id(), Utc::now() - Duration::minutes(1)));

        let response = run(&fake).await;

        assert_eq!(
            response,
            StartScheduledUserPurgesResponse {
                purged: 1,
                canceled: 1
            }
        );
        assert!(fake.user(owner.id()).is_some());
        assert!(fake.user(other.id()).is_none());
    }

    #[tokio::test]
    async fn a_purge_canceled_before_the_run_leaves_the_user_untouched() {
        use super::super::cancel_purge::{CancelUserPurgeRequest, CancelUserPurgeUseCase};

        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        fake.add_purge_request(scheduled(user.id(), Utc::now() - Duration::minutes(1)));
        CancelUserPurgeUseCase::new(fake.clone())
            .handle(&user_caller(user.id()), CancelUserPurgeRequest)
            .await
            .unwrap();

        let response = run(&fake).await;

        assert_eq!(
            response,
            StartScheduledUserPurgesResponse {
                purged: 0,
                canceled: 0
            }
        );
        assert!(fake.user(user.id()).is_some());
        assert!(
            fake.events()
                .iter()
                .all(|event| event.decode::<UserPurged>().is_err())
        );
    }

    #[tokio::test]
    async fn a_cancel_after_the_purge_finds_no_request() {
        use super::super::cancel_purge::{CancelUserPurgeRequest, CancelUserPurgeUseCase};

        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        fake.add_purge_request(scheduled(user.id(), Utc::now() - Duration::minutes(1)));
        run(&fake).await;

        let result = CancelUserPurgeUseCase::new(fake.clone())
            .handle(&user_caller(user.id()), CancelUserPurgeRequest)
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound(_))));
    }

    #[tokio::test]
    async fn rejects_a_caller_that_is_not_the_system() {
        let result = usecase(&FakeParty::new())
            .handle(
                &user_caller(Uuid::now_v7()),
                StartScheduledUserPurgesRequest,
            )
            .await;

        assert!(is_forbidden(&result));
    }
}
