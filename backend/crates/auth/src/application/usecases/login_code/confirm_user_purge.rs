use std::sync::Arc;

use chrono::{SubsecRound, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, ContactVerified, EventEnvelope, UserPurgeConfirmed};
use shared_kernel::value_objects::LoginCodePurpose;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::invalid_code;
use crate::application::config::AuthConfig;
use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
use crate::application::secrets::{hash_code, is_code_format, same};
use crate::enterprise::entities::login_code::{LoginCode, LoginCodeFields};

pub struct ConfirmUserPurgeRequest {
    pub purge_request_id: Uuid,
    pub code: String,
}

pub struct ConfirmUserPurgeResponse {
    pub data: LoginCode,
}

pub struct ConfirmUserPurgeUseCase {
    login_code_repository: Arc<dyn LoginCodeRepository>,
    config: AuthConfig,
}

impl ConfirmUserPurgeUseCase {
    pub fn new(login_code_repository: Arc<dyn LoginCodeRepository>, config: AuthConfig) -> Self {
        Self {
            login_code_repository,
            config,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: ConfirmUserPurgeRequest,
    ) -> Result<ConfirmUserPurgeResponse, UseCaseError> {
        let user_id = caller.require_user()?;
        if !is_code_format(&request.code) {
            return Err(invalid_code());
        }

        let now = Utc::now().trunc_subsecs(6);
        let code = self
            .login_code_repository
            .find_latest(user_id, LoginCodePurpose::UserPurge)
            .await?
            .filter(|code| {
                code.can_be_tried(now) && code.purge_request_id() == Some(request.purge_request_id)
            })
            .ok_or_else(invalid_code)?;
        if !self.login_code_repository.add_attempt(code.id()).await? {
            return Err(invalid_code());
        }
        let hash = hash_code(self.config.code_secret(), &request.code)?;
        if !same(&hash, code.code_hash()) {
            return Err(invalid_code());
        }

        let events = [
            EventEnvelope::new(
                caller,
                &UserPurgeConfirmed {
                    purge_request_id: request.purge_request_id,
                    user_id,
                },
            ),
            EventEnvelope::new(
                caller,
                &ContactVerified {
                    user_id,
                    channel: code.channel(),
                    destination: code.destination().to_string(),
                },
            ),
        ];
        let action = ActionPerformed::new(
            caller,
            "auth.login_code.confirm_user_purge",
            "login_code",
            code.id(),
        )
        .after(json!({
            "id": code.id(),
            "user_id": user_id,
            "purpose": code.purpose().as_str(),
            "purge_request_id": request.purge_request_id,
            "used_at": now,
        }))
        .subject_ids([user_id]);

        if !self
            .login_code_repository
            .confirm(code.id(), now, &action, &events)
            .await?
        {
            return Err(invalid_code());
        }

        let data = LoginCode::restore(LoginCodeFields {
            id: code.id(),
            user_id: code.user_id(),
            purpose: code.purpose(),
            purge_request_id: code.purge_request_id(),
            channel: code.channel(),
            destination: code.destination().to_string(),
            code_hash: code.code_hash().to_string(),
            attempts: code.attempts() + 1,
            expires_at: code.expires_at(),
            used_at: Some(now),
            created_at: code.created_at(),
        })?;
        Ok(ConfirmUserPurgeResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::events::InboxEntry;
    use shared_kernel::events::LoginCodeRequested;
    use shared_kernel::value_objects::Channel;
    use shared_kernel::{CallerKind, DomainError};

    use super::*;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::usecases::login_code::send_user_purge_code::{
        SendUserPurgeCodeRequest, SendUserPurgeCodeUseCase,
    };
    use crate::application::usecases::login_code::test_support::{config, sent_codes};

    struct Setup {
        codes: Arc<FakeLoginCodeRepository>,
        usecase: ConfirmUserPurgeUseCase,
        user_id: Uuid,
        purge_request_id: Uuid,
    }

    async fn setup() -> (Setup, LoginCodeRequested) {
        let codes = Arc::new(FakeLoginCodeRepository::default());
        let user_id = Uuid::now_v7();
        let purge_request_id = Uuid::now_v7();
        SendUserPurgeCodeUseCase::new(codes.clone(), config())
            .handle(
                &Caller::system(None),
                SendUserPurgeCodeRequest {
                    purge_request_id,
                    user_id,
                    channel: Channel::Email,
                    destination: "ana@example.com".into(),
                    inbox: InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "auth.UserPurgeRequested",
                    },
                },
            )
            .await
            .unwrap();
        let sent = sent_codes(&codes.events.lock().unwrap()).pop().unwrap();
        codes.events.lock().unwrap().clear();
        codes.actions.lock().unwrap().clear();
        let usecase = ConfirmUserPurgeUseCase::new(codes.clone(), config());
        (
            Setup {
                codes,
                usecase,
                user_id,
                purge_request_id,
            },
            sent,
        )
    }

    fn user(id: Uuid) -> Caller {
        Caller::new(Some(Uuid::now_v7()), CallerKind::User(id))
    }

    async fn confirm(
        setup: &Setup,
        caller: &Caller,
        purge_request_id: Uuid,
        code: &str,
    ) -> Result<ConfirmUserPurgeResponse, UseCaseError> {
        setup
            .usecase
            .handle(
                caller,
                ConfirmUserPurgeRequest {
                    purge_request_id,
                    code: code.into(),
                },
            )
            .await
    }

    fn is_invalid_code<T>(result: &Result<T, UseCaseError>) -> bool {
        matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invalid_code",
                ..
            }))
        )
    }

    fn wrong(code: &str) -> String {
        if code == "000000" { "111111" } else { "000000" }.into()
    }

    #[tokio::test]
    async fn confirms_the_code_and_publishes_user_purge_confirmed() {
        let (setup, sent) = setup().await;

        let response = confirm(
            &setup,
            &user(setup.user_id),
            setup.purge_request_id,
            &sent.code,
        )
        .await
        .unwrap();

        assert!(response.data.used_at().is_some());
        let events = setup.codes.events.lock().unwrap().clone();
        let confirmed = events[0].decode::<UserPurgeConfirmed>().unwrap();
        assert_eq!(confirmed.purge_request_id, setup.purge_request_id);
        assert_eq!(confirmed.user_id, setup.user_id);
        assert!(setup.codes.all()[0].used_at().is_some());
    }

    #[tokio::test]
    async fn publishes_contact_verified_for_the_code_destination() {
        let (setup, sent) = setup().await;

        confirm(
            &setup,
            &user(setup.user_id),
            setup.purge_request_id,
            &sent.code,
        )
        .await
        .unwrap();

        let events = setup.codes.events.lock().unwrap().clone();
        let verified = events[1].decode::<ContactVerified>().unwrap();
        assert_eq!(verified.user_id, setup.user_id);
        assert_eq!(verified.channel, Channel::Email);
        assert_eq!(verified.destination, "ana@example.com");
    }

    #[tokio::test]
    async fn records_the_action_without_the_code() {
        let (setup, sent) = setup().await;

        confirm(
            &setup,
            &user(setup.user_id),
            setup.purge_request_id,
            &sent.code,
        )
        .await
        .unwrap();

        let actions = setup.codes.actions.lock().unwrap().clone();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "auth.login_code.confirm_user_purge");
        assert_eq!(actions[0].subject_ids, vec![setup.user_id]);
        assert!(
            !serde_json::to_string(&actions[0].after)
                .unwrap()
                .contains(&sent.code)
        );
    }

    #[tokio::test]
    async fn rejects_a_wrong_code_and_counts_the_attempt() {
        let (setup, sent) = setup().await;

        let result = confirm(
            &setup,
            &user(setup.user_id),
            setup.purge_request_id,
            &wrong(&sent.code),
        )
        .await;

        assert!(is_invalid_code(&result));
        assert_eq!(setup.codes.all()[0].attempts(), 1);
        assert!(setup.codes.events.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn rejects_the_code_of_another_request() {
        let (setup, sent) = setup().await;

        let result = confirm(&setup, &user(setup.user_id), Uuid::now_v7(), &sent.code).await;

        assert!(is_invalid_code(&result));
    }

    #[tokio::test]
    async fn a_new_request_throttled_at_the_destination_has_no_working_code() {
        let (setup, sent) = setup().await;
        let newer = Uuid::now_v7();

        let resent = SendUserPurgeCodeUseCase::new(setup.codes.clone(), config())
            .handle(
                &Caller::system(None),
                SendUserPurgeCodeRequest {
                    purge_request_id: newer,
                    user_id: setup.user_id,
                    channel: Channel::Email,
                    destination: "ana@example.com".into(),
                    inbox: InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "auth.UserPurgeRequested",
                    },
                },
            )
            .await
            .unwrap();

        assert!(!resent.sent);
        assert!(sent_codes(&setup.codes.events.lock().unwrap()).is_empty());
        assert!(is_invalid_code(
            &confirm(&setup, &user(setup.user_id), newer, &sent.code).await
        ));
    }

    #[tokio::test]
    async fn rejects_the_code_of_another_user() {
        let (setup, sent) = setup().await;

        let result = confirm(
            &setup,
            &user(Uuid::now_v7()),
            setup.purge_request_id,
            &sent.code,
        )
        .await;

        assert!(is_invalid_code(&result));
    }

    #[tokio::test]
    async fn rejects_an_expired_code() {
        let (setup, sent) = setup().await;
        let id = setup.codes.all()[0].id();
        let past = Utc::now() - Duration::minutes(11);
        setup
            .codes
            .set_times(id, past, past + Duration::minutes(10));

        let result = confirm(
            &setup,
            &user(setup.user_id),
            setup.purge_request_id,
            &sent.code,
        )
        .await;

        assert!(is_invalid_code(&result));
    }

    #[tokio::test]
    async fn a_code_works_only_once() {
        let (setup, sent) = setup().await;
        let caller = user(setup.user_id);

        confirm(&setup, &caller, setup.purge_request_id, &sent.code)
            .await
            .unwrap();
        let again = confirm(&setup, &caller, setup.purge_request_id, &sent.code).await;

        assert!(is_invalid_code(&again));
    }

    #[tokio::test]
    async fn rejects_a_malformed_code() {
        let (setup, _) = setup().await;

        let result = confirm(&setup, &user(setup.user_id), setup.purge_request_id, "12ab").await;

        assert!(is_invalid_code(&result));
        assert_eq!(setup.codes.all()[0].attempts(), 0);
    }

    #[tokio::test]
    async fn rejects_an_anonymous_caller() {
        let (setup, sent) = setup().await;

        let result = confirm(
            &setup,
            &Caller::new(None, CallerKind::Anonymous),
            setup.purge_request_id,
            &sent.code,
        )
        .await;

        assert!(matches!(result, Err(UseCaseError::Unauthenticated)));
    }
}
