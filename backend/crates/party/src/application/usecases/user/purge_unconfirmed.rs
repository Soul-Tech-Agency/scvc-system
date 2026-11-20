use std::sync::Arc;

use chrono::{Duration, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, UserPurged};
use shared_kernel::{Caller, UseCaseError};

use super::{PERSONAL_FIELDS, snapshot};
use crate::application::repositories::UserRepository;
use crate::application::usecases::require_system;

const CONFIRMATION_WINDOW_HOURS: i64 = 24;

pub struct PurgeUnconfirmedUsersRequest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgeUnconfirmedUsersResponse {
    pub purged: u64,
}

pub struct PurgeUnconfirmedUsersUseCase {
    user_repository: Arc<dyn UserRepository>,
}

impl PurgeUnconfirmedUsersUseCase {
    pub(crate) fn new(user_repository: Arc<dyn UserRepository>) -> Self {
        Self { user_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: PurgeUnconfirmedUsersRequest,
    ) -> Result<PurgeUnconfirmedUsersResponse, UseCaseError> {
        require_system(caller)?;

        let cutoff = Utc::now() - Duration::hours(CONFIRMATION_WINDOW_HOURS);
        let users = self
            .user_repository
            .find_unconfirmed_before(cutoff)
            .await?;

        let mut purged = 0;
        for user in users {
            let action = ActionPerformed::new(
                caller,
                "party.user.purge_unconfirmed",
                "user",
                user.id(),
            )
            .before(snapshot(&user))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id()]);
            let event = EventEnvelope::new(caller, &UserPurged { user_id: user.id() });
            match self
                .user_repository
                .purge_unconfirmed(&user, &action, &[event])
                .await
            {
                Ok(true) => purged += 1,
                Ok(false) => {}
                Err(error) => {
                    tracing::error!(user_id = %user.id(), error = %error, "failed to purge an unconfirmed user");
                }
            }
        }

        Ok(PurgeUnconfirmedUsersResponse { purged })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::{Document, Email, Phone};

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, user_caller};
    use crate::enterprise::entities::User;
    use crate::enterprise::entities::user::tests::user_with;

    fn created_hours_ago(user: User, hours: i64) -> User {
        User::restore(
            user.id(),
            user.name().to_string(),
            user.email().clone(),
            user.phone().clone(),
            user.document().clone(),
            user.confirmed_at(),
            Utc::now() - Duration::hours(hours),
            user.deleted_at(),
        )
        .unwrap()
    }

    fn another(email: &str, phone: &str) -> User {
        User::new(
            "Bia",
            Email::new(email).unwrap(),
            Phone::new(phone).unwrap(),
            Document::new("11222333000181").unwrap(),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn purges_users_unconfirmed_for_more_than_a_day() {
        let fake = FakeParty::new();
        let old = created_hours_ago(
            user_with("ana@example.com", "+5514999999999", "52998224725"),
            25,
        );
        fake.add_user(old.clone());
        let usecase = PurgeUnconfirmedUsersUseCase::new(fake.clone());

        let response = usecase
            .handle(&Caller::system(None), PurgeUnconfirmedUsersRequest)
            .await
            .unwrap();

        assert_eq!(response.purged, 1);
        assert!(fake.user(old.id()).is_none());
        assert_eq!(
            fake.events()[0].decode::<UserPurged>().unwrap().user_id,
            old.id()
        );
    }

    #[tokio::test]
    async fn keeps_recent_and_confirmed_users() {
        let fake = FakeParty::new();
        let recent = created_hours_ago(another("bia@example.com", "+5514988887777"), 2);
        let mut confirmed = created_hours_ago(
            user_with("ana@example.com", "+5514999999999", "52998224725"),
            48,
        );
        confirmed.confirm(Utc::now());
        fake.add_user(recent.clone());
        fake.add_user(confirmed.clone());
        let usecase = PurgeUnconfirmedUsersUseCase::new(fake.clone());

        let response = usecase
            .handle(&Caller::system(None), PurgeUnconfirmedUsersRequest)
            .await
            .unwrap();

        assert_eq!(response.purged, 0);
        assert!(fake.user(recent.id()).is_some());
        assert!(fake.user(confirmed.id()).is_some());
    }

    #[tokio::test]
    async fn one_failure_does_not_stop_the_others() {
        let fake = FakeParty::new();
        let failing = created_hours_ago(another("bia@example.com", "+5514988887777"), 30);
        let ok = created_hours_ago(
            user_with("ana@example.com", "+5514999999999", "52998224725"),
            30,
        );
        fake.add_user(failing.clone());
        fake.add_user(ok.clone());
        fake.fail_for_user(failing.id());
        let usecase = PurgeUnconfirmedUsersUseCase::new(fake.clone());

        let response = usecase
            .handle(&Caller::system(None), PurgeUnconfirmedUsersRequest)
            .await
            .unwrap();

        assert_eq!(response.purged, 1);
        assert!(fake.user(ok.id()).is_none());
        assert!(fake.user(failing.id()).is_some());
    }

    #[tokio::test]
    async fn only_system_can_run_it() {
        let usecase = PurgeUnconfirmedUsersUseCase::new(FakeParty::new());

        let result = usecase
            .handle(
                &user_caller(uuid::Uuid::now_v7()),
                PurgeUnconfirmedUsersRequest,
            )
            .await;

        assert!(is_forbidden(&result));
    }
}
