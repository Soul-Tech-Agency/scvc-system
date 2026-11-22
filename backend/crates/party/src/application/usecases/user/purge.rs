use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, EventEnvelope, UserPurged};
use shared_kernel::{Caller, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, ensure_not_sole_owner, snapshot};
use crate::application::repositories::{
    CompanyRepository, UserPurgeRequestRepository, UserRepository,
};
use crate::application::usecases::require_system;
use crate::enterprise::entities::User;

pub(crate) struct PurgeUserRequest {
    pub(crate) purge_request_id: Uuid,
}

pub(crate) struct PurgeUserResponse {
    pub(crate) data: User,
}

pub(crate) struct PurgeUserUseCase {
    user_repository: Arc<dyn UserRepository>,
    company_repository: Arc<dyn CompanyRepository>,
    purge_request_repository: Arc<dyn UserPurgeRequestRepository>,
}

impl PurgeUserUseCase {
    pub(crate) fn new(
        user_repository: Arc<dyn UserRepository>,
        company_repository: Arc<dyn CompanyRepository>,
        purge_request_repository: Arc<dyn UserPurgeRequestRepository>,
    ) -> Self {
        Self {
            user_repository,
            company_repository,
            purge_request_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: PurgeUserRequest,
    ) -> Result<PurgeUserResponse, UseCaseError> {
        require_system(caller)?;

        let purge_request = self
            .purge_request_repository
            .find_by_id(request.purge_request_id)
            .await?
            .filter(|found| found.is_due(Utc::now()))
            .ok_or(UseCaseError::NotFound("user_purge_request"))?;
        let user_id = purge_request.user_id();
        let user = self
            .user_repository
            .find_by_id_including_removed(user_id)
            .await?
            .ok_or(UseCaseError::NotFound("user"))?;
        let mut companies = self.company_repository.find_by_user(user_id).await?;
        ensure_not_sole_owner(user_id, &companies)?;

        for company in &mut companies {
            company.purge_user(user_id)?;
        }

        let action = ActionPerformed::new(caller, "party.user.purge", "user", user.id())
            .before(snapshot(&user))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]);
        let event = EventEnvelope::new(caller, &UserPurged { user_id });
        let purged = self
            .user_repository
            .purge(&user, &companies, purge_request.id(), &action, &[event])
            .await?;
        if !purged {
            return Err(RepositoryError::Conflict("user_purge_requests_status".into()).into());
        }

        Ok(PurgeUserResponse { data: user })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{
        is_forbidden, is_not_found, rule_code, user_caller,
    };
    use crate::enterprise::entities::UserPurgeRequest;
    use crate::enterprise::entities::company::tests::{company, with_member};
    use crate::enterprise::entities::user::tests::user;
    use crate::enterprise::entities::user_purge_request::tests::scheduled;
    use crate::enterprise::value_objects::Role;

    fn usecase(fake: &Arc<FakeParty>) -> PurgeUserUseCase {
        PurgeUserUseCase::new(fake.clone(), fake.clone(), fake.clone())
    }

    fn due(fake: &Arc<FakeParty>, user_id: Uuid) -> UserPurgeRequest {
        let request = scheduled(user_id, Utc::now() - Duration::minutes(1));
        fake.add_purge_request(request.clone());
        request
    }

    async fn purge(
        fake: &Arc<FakeParty>,
        request: &UserPurgeRequest,
    ) -> Result<PurgeUserResponse, UseCaseError> {
        usecase(fake)
            .handle(
                &Caller::system(None),
                PurgeUserRequest {
                    purge_request_id: request.id(),
                },
            )
            .await
    }

    #[tokio::test]
    async fn deletes_the_user_every_membership_and_the_request() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let mut other = with_member(company(Uuid::now_v7()), user.id(), Role::Restricted);
        other.remove_user(user.id(), Utc::now()).unwrap();
        fake.add_company(other.clone());
        let request = due(&fake, user.id());

        let response = purge(&fake, &request).await.unwrap();

        assert_eq!(response.data, user);
        assert!(fake.user(user.id()).is_none());
        assert!(fake.purge_request(request.id()).is_none());
        let stored = fake.company(other.id()).unwrap();
        assert!(!stored.members().iter().any(|m| m.user_id() == user.id()));
    }

    #[tokio::test]
    async fn publishes_user_purged() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let request = due(&fake, user.id());

        purge(&fake, &request).await.unwrap();

        assert_eq!(
            fake.events()[0].decode::<UserPurged>().unwrap().user_id,
            user.id()
        );
        let action = &fake.actions()[0];
        assert_eq!(action.action, "party.user.purge");
        assert_eq!(action.subject_ids, vec![user.id()]);
        assert!(action.after.is_none());
    }

    #[tokio::test]
    async fn purges_a_user_removed_while_the_purge_was_scheduled() {
        let fake = FakeParty::new();
        let mut user = user();
        user.remove(Utc::now());
        fake.add_user(user.clone());
        let request = due(&fake, user.id());

        let response = purge(&fake, &request).await.unwrap();

        assert_eq!(response.data, user);
        assert!(fake.user(user.id()).is_none());
        assert!(fake.purge_request(request.id()).is_none());
        assert_eq!(
            fake.events()[0].decode::<UserPurged>().unwrap().user_id,
            user.id()
        );
    }

    #[tokio::test]
    async fn rejects_the_sole_owner() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        fake.add_company(company(user.id()));
        let request = due(&fake, user.id());

        let result = purge(&fake, &request).await;

        assert_eq!(rule_code(&result), Some("sole_owner"));
        assert!(fake.user(user.id()).is_some());
    }

    #[tokio::test]
    async fn never_purges_before_the_24_hours() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let request = scheduled(user.id(), Utc::now() + Duration::hours(1));
        fake.add_purge_request(request.clone());

        let result = purge(&fake, &request).await;

        assert!(is_not_found(&result));
        assert!(fake.user(user.id()).is_some());
    }

    #[tokio::test]
    async fn never_purges_with_a_request_awaiting_the_code() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let request = UserPurgeRequest::new(user.id(), Channel::Email);
        fake.add_purge_request(request.clone());

        let result = purge(&fake, &request).await;

        assert!(is_not_found(&result));
        assert!(fake.user(user.id()).is_some());
    }

    #[tokio::test]
    async fn rejects_a_caller_that_is_not_the_system() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let request = due(&fake, user.id());

        let result = usecase(&fake)
            .handle(
                &user_caller(user.id()),
                PurgeUserRequest {
                    purge_request_id: request.id(),
                },
            )
            .await;

        assert!(is_forbidden(&result));
        assert!(fake.user(user.id()).is_some());
    }
}
