use std::sync::Arc;

use chrono::{TimeDelta, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, UserPurged};
use shared_kernel::{Caller, UseCaseError};

use super::{PERSONAL_FIELDS, require_system, user_json};
use crate::application::repositories::traits::user_repository::UserRepository;
use crate::enterprise::entities::user::User;

const CONFIRMATION_HOURS: i64 = 24;

pub struct PurgeUnconfirmedUsersRequest;

pub struct PurgeUnconfirmedUsersResponse {
    pub data: Vec<User>,
}

pub struct PurgeUnconfirmedUsersUseCase {
    user_repository: Arc<dyn UserRepository>,
}

impl PurgeUnconfirmedUsersUseCase {
    pub fn new(user_repository: Arc<dyn UserRepository>) -> Self {
        Self { user_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: PurgeUnconfirmedUsersRequest,
    ) -> Result<PurgeUnconfirmedUsersResponse, UseCaseError> {
        require_system(caller)?;

        let created_before = Utc::now() - TimeDelta::hours(CONFIRMATION_HOURS);
        let mut purged = Vec::new();
        for user in self
            .user_repository
            .list_unconfirmed(created_before)
            .await?
        {
            let action =
                ActionPerformed::new(caller, "party.user.purge_unconfirmed", "user", user.id())
                    .before(user_json(&user))
                    .personal_fields(PERSONAL_FIELDS)
                    .subject_ids([user.id()]);
            let event = EventEnvelope::new(caller, &UserPurged { user_id: user.id() });

            if self
                .user_repository
                .purge_unconfirmed(&user, &action, &[event])
                .await?
            {
                purged.push(user);
            }
        }

        Ok(PurgeUnconfirmedUsersResponse { data: purged })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::fixtures::{decode, unconfirmed_user, user_caller};
    use crate::enterprise::entities::user::UserRecord;

    fn created_hours_ago(user: User, hours: i64, confirmed: bool) -> User {
        let created_at = Utc::now() - TimeDelta::hours(hours);
        User::restore(UserRecord {
            id: user.id(),
            name: user.name().to_string(),
            email: user.email().cloned(),
            email_proven_at: user.email_proven_at(),
            phone: user.phone().clone(),
            phone_proven_at: user.phone_proven_at(),
            document: user.document().clone(),
            confirmation_channel: user.confirmation_channel(),
            confirmed_at: confirmed.then_some(created_at),
            created_at,
            deleted_at: None,
            replacements: Vec::new(),
        })
        .unwrap()
    }

    fn user(email: &str, phone: &str, document: &str) -> User {
        unconfirmed_user("Ana", email, phone, document)
    }

    #[tokio::test]
    async fn purges_users_not_confirmed_within_24_hours() {
        let old = created_hours_ago(
            user("ana@example.com", "+5514999999999", "52998224725"),
            25,
            false,
        );
        let recent = created_hours_ago(
            user("bia@example.com", "+5514988888888", "11144477735"),
            23,
            false,
        );
        let confirmed = created_hours_ago(
            user("cia@example.com", "+5514977777777", "12345678909"),
            48,
            true,
        );
        let repository = Arc::new(FakeUserRepository::with(vec![
            old.clone(),
            recent.clone(),
            confirmed.clone(),
        ]));

        let purged = PurgeUnconfirmedUsersUseCase::new(repository.clone())
            .handle(&Caller::system(None), PurgeUnconfirmedUsersRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(purged, std::slice::from_ref(&old));
        assert!(repository.stored(old.id()).is_none());
        assert!(repository.stored(recent.id()).is_some());
        assert!(repository.stored(confirmed.id()).is_some());
    }

    #[tokio::test]
    async fn publishes_user_purged_and_audits_each_user() {
        let old = created_hours_ago(
            user("ana@example.com", "+5514999999999", "52998224725"),
            30,
            false,
        );
        let repository = Arc::new(FakeUserRepository::with(vec![old.clone()]));

        PurgeUnconfirmedUsersUseCase::new(repository.clone())
            .handle(&Caller::system(None), PurgeUnconfirmedUsersRequest)
            .await
            .unwrap();

        assert_eq!(
            decode::<UserPurged>(&repository.events()[0]),
            UserPurged { user_id: old.id() }
        );
        let actions = repository.actions();
        assert_eq!(actions[0].action, "party.user.purge_unconfirmed");
        assert_eq!(actions[0].subject_ids, [old.id()]);
        assert_eq!(actions[0].after, None);
    }

    #[tokio::test]
    async fn only_system_can_purge() {
        let repository = Arc::new(FakeUserRepository::default());

        assert!(matches!(
            PurgeUnconfirmedUsersUseCase::new(repository)
                .handle(
                    &user_caller(uuid::Uuid::now_v7()),
                    PurgeUnconfirmedUsersRequest
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn a_second_run_purges_nothing() {
        let old = created_hours_ago(
            user("ana@example.com", "+5514999999999", "52998224725"),
            25,
            false,
        );
        let repository = Arc::new(FakeUserRepository::with(vec![old]));
        let usecase = PurgeUnconfirmedUsersUseCase::new(repository.clone());

        let first = usecase
            .handle(&Caller::system(None), PurgeUnconfirmedUsersRequest)
            .await
            .unwrap();
        let second = usecase
            .handle(&Caller::system(None), PurgeUnconfirmedUsersRequest)
            .await
            .unwrap();

        assert_eq!(first.data.len(), 1);
        assert!(second.data.is_empty());
        assert_eq!(repository.events().len(), 1);
    }

    #[tokio::test]
    async fn publishes_one_event_and_one_audit_record_per_purged_user() {
        let first = created_hours_ago(
            user("ana@example.com", "+5514999999999", "52998224725"),
            30,
            false,
        );
        let second = created_hours_ago(
            user("bia@example.com", "+5514988888888", "11144477735"),
            48,
            false,
        );
        let repository = Arc::new(FakeUserRepository::with(vec![
            first.clone(),
            second.clone(),
        ]));

        PurgeUnconfirmedUsersUseCase::new(repository.clone())
            .handle(&Caller::system(None), PurgeUnconfirmedUsersRequest)
            .await
            .unwrap();

        let mut purged: Vec<_> = repository
            .events()
            .iter()
            .map(|event| decode::<UserPurged>(event).user_id)
            .collect();
        purged.sort();
        let mut expected = vec![first.id(), second.id()];
        expected.sort();
        assert_eq!(purged, expected);
        assert_eq!(repository.actions().len(), 2);
    }

    #[tokio::test]
    async fn the_contacts_of_a_purged_user_are_free_again() {
        let old = created_hours_ago(
            user("ana@example.com", "+5514999999999", "52998224725"),
            25,
            false,
        );
        let repository = Arc::new(FakeUserRepository::with(vec![old]));
        PurgeUnconfirmedUsersUseCase::new(repository.clone())
            .handle(&Caller::system(None), PurgeUnconfirmedUsersRequest)
            .await
            .unwrap();

        let again = crate::application::usecases::user::register::RegisterUserUseCase::new(
            repository.clone(),
        )
        .handle(
            &crate::application::usecases::fixtures::anonymous(),
            crate::application::usecases::user::register::RegisterUserRequest {
                name: "Ana".to_string(),
                email: Some("ana@example.com".to_string()),
                phone: "+5514999999999".to_string(),
                document: "52998224725".to_string(),
                confirmation_channel: shared_kernel::value_objects::Channel::Email,
            },
        )
        .await;

        assert!(again.is_ok());
    }

    #[tokio::test]
    async fn an_anonymous_caller_cannot_purge() {
        let repository = Arc::new(FakeUserRepository::default());

        assert!(matches!(
            PurgeUnconfirmedUsersUseCase::new(repository)
                .handle(
                    &crate::application::usecases::fixtures::anonymous(),
                    PurgeUnconfirmedUsersRequest
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
