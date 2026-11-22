use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, ContactVerified, EventEnvelope, UserConfirmed};
use shared_kernel::value_objects::LoginCodePurpose;
use shared_kernel::{Caller, UseCaseError};

use super::{PERSONAL_FIELDS, session_json};
use crate::application::config::AuthConfig;
use crate::application::ports::user_directory::{Contact, UserDirectory};
use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::application::secrets::{generate_secret, hash_code, hash_secret, is_code_format, same};
use crate::application::usecases::login_code::invalid_code;
use crate::enterprise::entities::session::Session;

pub struct RegisterSessionRequest {
    pub contact: String,
    pub code: String,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
}

pub struct RegisterSessionResponse {
    pub data: Session,
    pub token: String,
}

pub struct RegisterSessionUseCase {
    users: Arc<dyn UserDirectory>,
    login_code_repository: Arc<dyn LoginCodeRepository>,
    session_repository: Arc<dyn SessionRepository>,
    config: AuthConfig,
}

impl RegisterSessionUseCase {
    pub fn new(
        users: Arc<dyn UserDirectory>,
        login_code_repository: Arc<dyn LoginCodeRepository>,
        session_repository: Arc<dyn SessionRepository>,
        config: AuthConfig,
    ) -> Self {
        Self {
            users,
            login_code_repository,
            session_repository,
            config,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: RegisterSessionRequest,
    ) -> Result<RegisterSessionResponse, UseCaseError> {
        let contact = Contact::parse(&request.contact).map_err(|_| invalid_code())?;
        if !is_code_format(&request.code) {
            return Err(invalid_code());
        }
        let user = self
            .users
            .find_by_contact(&contact)
            .await?
            .ok_or_else(invalid_code)?;
        let purpose = if user.confirmed {
            LoginCodePurpose::Login
        } else {
            LoginCodePurpose::SignUp
        };

        let now = Utc::now();
        let code = self
            .login_code_repository
            .find_latest(user.id, purpose)
            .await?
            .filter(|code| code.can_be_tried(now) && code.destination() == contact.as_str())
            .ok_or_else(invalid_code)?;
        if !self.login_code_repository.add_attempt(code.id()).await? {
            return Err(invalid_code());
        }
        let hash = hash_code(self.config.code_secret(), &request.code)?;
        if !same(&hash, code.code_hash()) {
            return Err(invalid_code());
        }

        let token = generate_secret()?;
        let session = Session::new(
            user.id,
            hash_secret(&token),
            request.ip,
            request.user_agent,
            now,
        )?;
        let mut events = match purpose {
            LoginCodePurpose::SignUp => vec![EventEnvelope::new(
                caller,
                &UserConfirmed { user_id: user.id },
            )],
            _ => Vec::new(),
        };
        events.push(EventEnvelope::new(
            caller,
            &ContactVerified {
                user_id: user.id,
                channel: contact.channel(),
                destination: code.destination().to_string(),
            },
        ));
        let action = ActionPerformed::new(caller, "auth.session.register", "session", session.id())
            .after(session_json(&session))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id]);

        if !self
            .session_repository
            .register(&session, code.id(), &action, &events)
            .await?
        {
            return Err(invalid_code());
        }

        Ok(RegisterSessionResponse {
            data: session,
            token,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::events::LoginCodeRequested;
    use shared_kernel::value_objects::Channel;
    use shared_kernel::{CallerKind, DomainError};
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::user_directory::FakeUserDirectory;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::login_code::register::{
        RegisterLoginCodeRequest, RegisterLoginCodeUseCase,
    };
    use crate::application::usecases::login_code::test_support::{config, sent_codes};
    use crate::enterprise::entities::login_code::LoginCode;

    struct Setup {
        users: Arc<FakeUserDirectory>,
        codes: Arc<FakeLoginCodeRepository>,
        sessions: Arc<FakeSessionRepository>,
        usecase: RegisterSessionUseCase,
        request_code: RegisterLoginCodeUseCase,
    }

    fn setup() -> Setup {
        let users = Arc::new(FakeUserDirectory::default());
        let codes = Arc::new(FakeLoginCodeRepository::default());
        let sessions = Arc::new(FakeSessionRepository::new(codes.clone()));
        let usecase =
            RegisterSessionUseCase::new(users.clone(), codes.clone(), sessions.clone(), config());
        let request_code = RegisterLoginCodeUseCase::new(users.clone(), codes.clone(), config());
        Setup {
            users,
            codes,
            sessions,
            usecase,
            request_code,
        }
    }

    fn anonymous() -> Caller {
        Caller::new(Some(Uuid::now_v7()), CallerKind::Anonymous)
    }

    async fn ask_code(setup: &Setup, contact: &str) -> LoginCodeRequested {
        setup
            .request_code
            .handle(
                &anonymous(),
                RegisterLoginCodeRequest {
                    contact: contact.into(),
                },
            )
            .await
            .unwrap();
        sent_codes(&setup.codes.events.lock().unwrap())
            .pop()
            .unwrap()
    }

    async fn login(
        setup: &Setup,
        contact: &str,
        code: &str,
    ) -> Result<RegisterSessionResponse, UseCaseError> {
        setup
            .usecase
            .handle(
                &anonymous(),
                RegisterSessionRequest {
                    contact: contact.into(),
                    code: code.into(),
                    ip: Some("10.0.0.1".into()),
                    user_agent: Some("Mozilla/5.0".into()),
                },
            )
            .await
    }

    fn wrong(code: &str) -> String {
        let digit = (code.as_bytes()[0] - b'0' + 1) % 10;
        format!("{digit}{}", &code[1..])
    }

    fn is_invalid_code(result: &Result<RegisterSessionResponse, UseCaseError>) -> bool {
        matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invalid_code",
                ..
            }))
        )
    }

    #[tokio::test]
    async fn opens_a_session_with_a_valid_code() {
        let setup = setup();
        let user = setup.users.add("ana@example.com", "+5514999999999", true);
        let sent = ask_code(&setup, "ana@example.com").await;

        let response = login(&setup, "ANA@example.com", &sent.code).await.unwrap();

        assert_eq!(response.data.user_id(), user.id);
        assert_eq!(response.data.token_hash(), hash_secret(&response.token));
        assert_eq!(response.data.ip(), Some("10.0.0.1"));
        assert_eq!(response.data.user_agent(), Some("Mozilla/5.0"));
        assert_eq!(setup.sessions.all().len(), 1);
        assert!(setup.codes.all()[0].used_at().is_some());
        let events = setup.sessions.events.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].decode::<ContactVerified>().unwrap(),
            ContactVerified {
                user_id: user.id,
                channel: Channel::Email,
                destination: "ana@example.com".into(),
            }
        );
    }

    #[tokio::test]
    async fn a_sign_up_code_also_confirms_the_user() {
        let setup = setup();
        let user = setup.users.add("ana@example.com", "+5514999999999", false);
        let sent = ask_code(&setup, "+5514999999999").await;

        login(&setup, "+55 14 99999-9999", &sent.code)
            .await
            .unwrap();

        let events = setup.sessions.events.lock().unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].event_type, "UserConfirmed");
        assert_eq!(
            events[0].decode::<UserConfirmed>().unwrap().user_id,
            user.id
        );
        assert_eq!(
            events[1].decode::<ContactVerified>().unwrap(),
            ContactVerified {
                user_id: user.id,
                channel: Channel::WhatsApp,
                destination: "+5514999999999".into(),
            }
        );
    }

    #[tokio::test]
    async fn a_code_works_only_once() {
        let setup = setup();
        setup.users.add("ana@example.com", "+5514999999999", true);
        let sent = ask_code(&setup, "ana@example.com").await;

        login(&setup, "ana@example.com", &sent.code).await.unwrap();

        assert!(is_invalid_code(
            &login(&setup, "ana@example.com", &sent.code).await
        ));
    }

    #[tokio::test]
    async fn rejects_a_wrong_code_and_counts_the_attempt() {
        let setup = setup();
        setup.users.add("ana@example.com", "+5514999999999", true);
        let sent = ask_code(&setup, "ana@example.com").await;

        assert!(is_invalid_code(
            &login(&setup, "ana@example.com", &wrong(&sent.code)).await
        ));

        assert_eq!(setup.codes.all()[0].attempts(), 1);
        assert!(setup.sessions.all().is_empty());
    }

    #[tokio::test]
    async fn five_wrong_attempts_invalidate_the_code() {
        let setup = setup();
        setup.users.add("ana@example.com", "+5514999999999", true);
        let sent = ask_code(&setup, "ana@example.com").await;

        for _ in 0..5 {
            assert!(is_invalid_code(
                &login(&setup, "ana@example.com", &wrong(&sent.code)).await
            ));
        }

        assert!(is_invalid_code(
            &login(&setup, "ana@example.com", &sent.code).await
        ));
    }

    #[tokio::test]
    async fn the_right_code_still_works_after_four_wrong_attempts() {
        let setup = setup();
        setup.users.add("ana@example.com", "+5514999999999", true);
        let sent = ask_code(&setup, "ana@example.com").await;

        for _ in 0..4 {
            assert!(is_invalid_code(
                &login(&setup, "ana@example.com", &wrong(&sent.code)).await
            ));
        }

        assert!(login(&setup, "ana@example.com", &sent.code).await.is_ok());
    }

    #[tokio::test]
    async fn rejects_an_expired_code() {
        let setup = setup();
        setup.users.add("ana@example.com", "+5514999999999", true);
        let sent = ask_code(&setup, "ana@example.com").await;
        let code = setup.codes.all()[0].clone();
        setup.codes.set_times(
            code.id(),
            code.created_at() - Duration::minutes(10),
            Utc::now() - Duration::seconds(1),
        );

        assert!(is_invalid_code(
            &login(&setup, "ana@example.com", &sent.code).await
        ));
    }

    #[tokio::test]
    async fn rejects_an_unknown_contact_with_the_same_answer() {
        let setup = setup();

        assert!(is_invalid_code(
            &login(&setup, "ghost@example.com", "123456").await
        ));
        assert!(is_invalid_code(
            &login(&setup, "not a contact", "123456").await
        ));
    }

    #[tokio::test]
    async fn rejects_a_code_that_is_not_six_digits() {
        let setup = setup();
        setup.users.add("ana@example.com", "+5514999999999", true);
        ask_code(&setup, "ana@example.com").await;

        assert!(is_invalid_code(
            &login(&setup, "ana@example.com", "12345").await
        ));
        assert_eq!(setup.codes.all()[0].attempts(), 0);
    }

    #[tokio::test]
    async fn a_new_code_invalidates_the_previous_one() {
        let setup = setup();
        setup.users.add("ana@example.com", "+5514999999999", true);
        let first = ask_code(&setup, "ana@example.com").await;
        let older = setup.codes.all()[0].clone();
        setup.codes.set_times(
            older.id(),
            older.created_at() - Duration::minutes(2),
            older.expires_at(),
        );
        let second = ask_code(&setup, "ana@example.com").await;
        assert_ne!(first.code, second.code);

        assert!(is_invalid_code(
            &login(&setup, "ana@example.com", &first.code).await
        ));
        assert!(login(&setup, "ana@example.com", &second.code).await.is_ok());
    }

    #[tokio::test]
    async fn rejects_a_code_sent_to_another_contact_of_the_user() {
        let setup = setup();
        setup.users.add("ana@example.com", "+5514999999999", true);
        let sent = ask_code(&setup, "ana@example.com").await;

        assert!(is_invalid_code(
            &login(&setup, "+5514999999999", &sent.code).await
        ));
    }

    #[tokio::test]
    async fn rejects_a_login_code_for_an_unconfirmed_user() {
        let setup = setup();
        let user = setup.users.add("ana@example.com", "+5514999999999", false);
        setup.codes.insert(
            LoginCode::new(
                user.id,
                LoginCodePurpose::Login,
                None,
                Channel::Email,
                "ana@example.com".into(),
                hash_code(config().code_secret(), "123456").unwrap(),
                Utc::now(),
            )
            .unwrap(),
        );

        assert!(is_invalid_code(
            &login(&setup, "ana@example.com", "123456").await
        ));
    }

    #[tokio::test]
    async fn records_the_session_with_personal_fields_and_no_secrets() {
        let setup = setup();
        let user = setup.users.add("ana@example.com", "+5514999999999", true);
        let sent = ask_code(&setup, "ana@example.com").await;

        let response = login(&setup, "ana@example.com", &sent.code).await.unwrap();

        let actions = setup.sessions.actions.lock().unwrap();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "auth.session.register");
        assert_eq!(actions[0].entity_id, response.data.id());
        assert_eq!(
            actions[0].personal_fields,
            vec!["/ip".to_string(), "/user_agent".to_string()]
        );
        assert_eq!(actions[0].subject_ids, vec![user.id]);
        let text = serde_json::to_string(&actions[0]).unwrap();
        assert!(!text.contains(&response.token));
        assert!(!text.contains(response.data.token_hash()));
        assert!(!text.contains(&sent.code));
    }

    fn stored_code(user_id: Uuid, purpose: LoginCodePurpose, code: &str) -> LoginCode {
        LoginCode::new(
            user_id,
            purpose,
            None,
            Channel::Email,
            "ana@example.com".into(),
            hash_code(config().code_secret(), code).unwrap(),
            Utc::now(),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn a_contact_change_code_never_opens_a_session() {
        let setup = setup();
        let user = setup.users.add("ana@example.com", "+5514999999999", true);
        setup.codes.insert(stored_code(
            user.id,
            LoginCodePurpose::ContactChange,
            "123456",
        ));

        let result = login(&setup, "ana@example.com", "123456").await;

        assert!(is_invalid_code(&result));
        assert!(setup.sessions.actions.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_sign_up_code_does_not_work_once_the_user_is_confirmed() {
        let setup = setup();
        let user = setup.users.add("ana@example.com", "+5514999999999", true);
        setup
            .codes
            .insert(stored_code(user.id, LoginCodePurpose::SignUp, "123456"));

        let result = login(&setup, "ana@example.com", "123456").await;

        assert!(is_invalid_code(&result));
    }

    #[tokio::test]
    async fn a_login_code_publishes_no_user_confirmed() {
        let setup = setup();
        let user = setup.users.add("ana@example.com", "+5514999999999", true);
        setup
            .codes
            .insert(stored_code(user.id, LoginCodePurpose::Login, "123456"));

        let result = login(&setup, "ana@example.com", "123456").await;

        assert!(result.is_ok());
        let events = setup.sessions.events.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type, "ContactVerified");
    }

    #[tokio::test]
    async fn the_code_is_checked_against_the_normalized_contact() {
        let setup = setup();
        let user = setup.users.add("ana@example.com", "+5514999999999", true);
        setup
            .codes
            .insert(stored_code(user.id, LoginCodePurpose::Login, "012345"));

        let result = login(&setup, "  ANA@Example.com ", "012345").await;

        assert!(result.is_ok());
    }
}
