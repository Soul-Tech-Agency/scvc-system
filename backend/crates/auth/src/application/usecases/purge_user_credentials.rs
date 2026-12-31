use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::require_system;
use crate::application::repositories::traits::credential_repository::{
    CredentialCount, CredentialRepository,
};

pub struct PurgeUserCredentialsRequest {
    pub user_id: Uuid,
    pub inbox: InboxEntry,
}

pub struct PurgeUserCredentialsResponse {
    pub data: CredentialCount,
}

pub struct PurgeUserCredentialsUseCase {
    credential_repository: Arc<dyn CredentialRepository>,
}

impl PurgeUserCredentialsUseCase {
    pub fn new(credential_repository: Arc<dyn CredentialRepository>) -> Self {
        Self {
            credential_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: PurgeUserCredentialsRequest,
    ) -> Result<PurgeUserCredentialsResponse, UseCaseError> {
        require_system(caller)?;

        let count = self
            .credential_repository
            .count_of_user(request.user_id)
            .await?;
        if count.is_zero() {
            self.credential_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(PurgeUserCredentialsResponse { data: count });
        }

        let action = ActionPerformed::new(caller, "auth.user_purged", "user", request.user_id)
            .after(json!({
                "sessions": count.sessions,
                "login_codes": count.login_codes,
                "login_code_attempts": count.login_code_attempts,
                "login_activity": count.login_activity,
                "login_notices": count.login_notices,
            }))
            .subject_ids([request.user_id]);
        let purged = self
            .credential_repository
            .purge_user(request.user_id, &action, &request.inbox)
            .await?;

        Ok(PurgeUserCredentialsResponse {
            data: if purged {
                count
            } else {
                CredentialCount::default()
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};

    use super::*;
    use crate::application::repositories::fakes::credential_repository::FakeCredentialRepository;
    use crate::application::repositories::fakes::login_activity_repository::{
        FakeLoginActivityRepository, LoginNotice,
    };
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::fixtures::login_try;
    use crate::application::usecases::session::list::tests::session_of;
    use crate::enterprise::entities::login_code::LoginCode;

    fn code_of(user_id: Uuid) -> LoginCode {
        LoginCode::new(
            user_id,
            LoginCodePurpose::SignUp,
            None,
            Channel::Email,
            "ana@example.com",
            "hash".to_string(),
        )
        .unwrap()
    }

    fn request(user_id: Uuid) -> PurgeUserCredentialsRequest {
        PurgeUserCredentialsRequest {
            user_id,
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "auth.UserPurged",
            },
        }
    }

    #[tokio::test]
    async fn deletes_the_sessions_and_tries_and_expires_the_codes_of_the_purged_user_only() {
        let user_id = Uuid::now_v7();
        let stranger = Uuid::now_v7();
        let codes = Arc::new(FakeLoginCodeRepository::with(vec![
            code_of(user_id),
            code_of(stranger),
        ]));
        codes.add_failed_tries(user_id, 3, chrono::Utc::now());
        codes.add_failed_tries(stranger, 1, chrono::Utc::now());
        let sessions = Arc::new(FakeSessionRepository::with(vec![
            session_of(user_id),
            session_of(user_id),
            session_of(stranger),
        ]));
        let credentials = Arc::new(FakeCredentialRepository::new(
            sessions.clone(),
            codes.clone(),
        ));
        let request = request(user_id);
        let inbox = request.inbox;

        let purged = PurgeUserCredentialsUseCase::new(credentials.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap()
            .data;

        assert_eq!(
            purged,
            CredentialCount {
                sessions: 2,
                login_codes: 1,
                login_code_attempts: 3,
                ..CredentialCount::default()
            }
        );
        assert!(
            sessions
                .all()
                .iter()
                .all(|session| session.user_id() == stranger)
        );
        let now = chrono::Utc::now();
        assert_eq!(codes.all().len(), 2);
        assert!(
            codes
                .all()
                .iter()
                .all(|code| code.is_usable(now) == (code.user_id() == stranger))
        );
        assert!(
            codes
                .tries()
                .iter()
                .all(|code_try| code_try.user_id == stranger)
        );
        assert!(credentials.inbox_contains(&inbox));
        let action = &credentials.actions()[0];
        assert_eq!(action.action, "auth.user_purged");
        assert_eq!(action.entity_id, user_id);
        assert_eq!(
            action.after,
            Some(json!({
                "sessions": 2,
                "login_codes": 1,
                "login_code_attempts": 3,
                "login_activity": 0,
                "login_notices": 0,
            }))
        );
        assert_eq!(action.subject_ids, [user_id]);
    }

    #[tokio::test]
    async fn deletes_the_login_tries_and_the_warning_of_the_purged_user_only() {
        let (user_id, stranger) = (Uuid::now_v7(), Uuid::now_v7());
        let now = shared_kernel::now();
        let notice_of = |user_id: Uuid| LoginNotice {
            user_id,
            notified_at: now,
        };
        let kept = login_try(stranger, now);
        let activity = Arc::new(FakeLoginActivityRepository::with(
            vec![
                login_try(user_id, now),
                login_try(user_id, now),
                kept.clone(),
            ],
            vec![notice_of(user_id), notice_of(stranger)],
        ));
        let credentials =
            Arc::new(FakeCredentialRepository::default().with_activity(activity.clone()));

        let purged = PurgeUserCredentialsUseCase::new(credentials.clone())
            .handle(&Caller::system(None), request(user_id))
            .await
            .unwrap()
            .data;

        assert_eq!((purged.login_activity, purged.login_notices), (2, 1));
        assert_eq!(activity.all(), vec![kept]);
        assert_eq!(activity.notices(), vec![notice_of(stranger)]);
        assert_eq!(
            credentials.actions()[0].after,
            Some(json!({
                "sessions": 0,
                "login_codes": 0,
                "login_code_attempts": 0,
                "login_activity": 2,
                "login_notices": 1,
            }))
        );
    }

    #[tokio::test]
    async fn purges_a_user_who_has_only_tries_left_and_audits_their_count() {
        let user_id = Uuid::now_v7();
        let codes = Arc::new(FakeLoginCodeRepository::default());
        codes.add_failed_tries(user_id, 2, chrono::Utc::now());
        let credentials = Arc::new(FakeCredentialRepository::new(
            Arc::new(FakeSessionRepository::default()),
            codes.clone(),
        ));

        let purged = PurgeUserCredentialsUseCase::new(credentials.clone())
            .handle(&Caller::system(None), request(user_id))
            .await
            .unwrap()
            .data;

        assert_eq!(
            purged,
            CredentialCount {
                login_code_attempts: 2,
                ..CredentialCount::default()
            }
        );
        assert!(codes.tries().is_empty());
        assert_eq!(
            credentials.actions()[0].after,
            Some(json!({
                "sessions": 0,
                "login_codes": 0,
                "login_code_attempts": 2,
                "login_activity": 0,
                "login_notices": 0,
            }))
        );
    }

    #[tokio::test]
    async fn an_event_delivered_twice_records_one_action() {
        let user_id = Uuid::now_v7();
        let sessions = Arc::new(FakeSessionRepository::with(vec![session_of(user_id)]));
        let credentials = Arc::new(FakeCredentialRepository::new(
            sessions,
            Arc::new(FakeLoginCodeRepository::default()),
        ));
        let first = request(user_id);
        let again = PurgeUserCredentialsRequest {
            user_id,
            inbox: first.inbox,
        };
        let usecase = PurgeUserCredentialsUseCase::new(credentials.clone());
        usecase.handle(&Caller::system(None), first).await.unwrap();

        let response = usecase.handle(&Caller::system(None), again).await.unwrap();

        assert!(response.data.is_zero());
        assert_eq!(credentials.actions().len(), 1);
    }

    #[tokio::test]
    async fn without_credentials_records_only_the_inbox_entry() {
        let credentials = Arc::new(FakeCredentialRepository::default());
        let request = request(Uuid::now_v7());
        let inbox = request.inbox;

        PurgeUserCredentialsUseCase::new(credentials.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(credentials.inbox_contains(&inbox));
        assert!(credentials.actions().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_purges_credentials() {
        let user_id = Uuid::now_v7();
        let credentials = Arc::new(FakeCredentialRepository::default());

        assert!(matches!(
            PurgeUserCredentialsUseCase::new(credentials)
                .handle(
                    &Caller::new(None, CallerKind::User(user_id)),
                    request(user_id)
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
