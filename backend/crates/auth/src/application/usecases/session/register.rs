use std::hint::black_box;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, EventEnvelope, UserConfirmed};
use shared_kernel::value_objects::LoginCodePurpose;
use shared_kernel::{Caller, UseCaseError};
use tokio::time::Instant;

use super::{PERSONAL_FIELDS, session_json};
use crate::application::ports::user_directory::{DirectoryUser, UserDirectory};
use crate::application::repositories::traits::login_code_repository::{
    Attempt, LoginCodeRepository,
};
use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::application::usecases::answer_floor::{ANSWER_FLOOR, wait_out};
use crate::application::usecases::lockout_protection::LockoutProtection;
use crate::application::usecases::login_code;
use crate::application::usecases::random_secret;
use crate::enterprise::entities::login_activity::{LoginActivity, MAX_DELAY, Tried};
use crate::enterprise::entities::login_code::invalid_code;
use crate::enterprise::entities::session::Session;
use crate::enterprise::value_objects::contact::Contact;
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;
use crate::enterprise::value_objects::secret::Secret;

const SESSION_PURPOSES: [LoginCodePurpose; 2] = [LoginCodePurpose::SignUp, LoginCodePurpose::Login];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refusal {
    Compared,
    NotCompared,
}

pub struct RegisterSessionRequest {
    pub contact: String,
    pub code: String,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub device: Option<String>,
}

pub struct RegisterSessionResponse {
    pub data: Session,
    pub token: Secret,
    pub device: Secret,
}

pub struct RegisterSessionUseCase {
    login_code_repository: Arc<dyn LoginCodeRepository>,
    session_repository: Arc<dyn SessionRepository>,
    user_directory: Arc<dyn UserDirectory>,
    code_secret: CodeSecret,
    refusal_floor: Duration,
    lockout_protection: Option<Arc<LockoutProtection>>,
}

impl RegisterSessionUseCase {
    pub fn new(
        login_code_repository: Arc<dyn LoginCodeRepository>,
        session_repository: Arc<dyn SessionRepository>,
        user_directory: Arc<dyn UserDirectory>,
        code_secret: CodeSecret,
    ) -> Self {
        Self {
            login_code_repository,
            session_repository,
            user_directory,
            code_secret,
            refusal_floor: ANSWER_FLOOR,
            lockout_protection: None,
        }
    }

    pub fn protected_by(mut self, lockout_protection: Option<Arc<LockoutProtection>>) -> Self {
        self.lockout_protection = lockout_protection;
        self
    }

    #[cfg(test)]
    fn with_refusal_floor(mut self, refusal_floor: Duration) -> Self {
        self.refusal_floor = refusal_floor;
        self
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: RegisterSessionRequest,
    ) -> Result<RegisterSessionResponse, UseCaseError> {
        let started = Instant::now();
        let contact = Contact::parse(&request.contact)?;
        match self.open(caller, &contact, &request).await {
            Ok(Ok(response)) => Ok(response),
            Ok(Err((refusal, delay))) => {
                if refusal == Refusal::NotCompared {
                    black_box(self.code_secret.matches_dummy(black_box(&request.code)));
                }
                self.wait_out_refusal(started, delay).await;
                Err(invalid_code().into())
            }
            Err(error) => {
                self.wait_out_refusal(started, Duration::ZERO).await;
                Err(error)
            }
        }
    }

    async fn wait_out_refusal(&self, started: Instant, delay: Duration) {
        let delay = delay.max(self.refusal_floor);
        match &self.lockout_protection {
            Some(protection) => protection.wait_out(started, delay, "login refusal").await,
            None => wait_out(started, delay, "login refusal").await,
        }
    }

    async fn open(
        &self,
        caller: &Caller,
        contact: &Contact,
        request: &RegisterSessionRequest,
    ) -> Result<Result<RegisterSessionResponse, (Refusal, Duration)>, UseCaseError> {
        let user = self
            .user_directory
            .find_by_contact(contact)
            .await?
            .filter(|user| user.logs_in_with(contact));
        let (counted_try, delay) = match &self.lockout_protection {
            Some(protection) => {
                let user_id = user.as_ref().map(|user| user.id);
                let (ip, device) = (request.ip.as_deref(), request.device.as_deref());
                match protection.count_login(contact, user_id, ip, device).await? {
                    (_, Tried::Locked) => return Ok(Err((Refusal::NotCompared, MAX_DELAY))),
                    (activity, Tried::Counted { delay }) => (Some(activity), delay),
                }
            }
            None => (None, Duration::ZERO),
        };
        let Some(user) = user else {
            return Ok(Err((Refusal::NotCompared, delay)));
        };
        let opened = self.open_for(caller, &user, counted_try, request).await?;
        Ok(opened.map_err(|refusal| (refusal, delay)))
    }

    async fn open_for(
        &self,
        caller: &Caller,
        user: &DirectoryUser,
        counted_try: Option<LoginActivity>,
        request: &RegisterSessionRequest,
    ) -> Result<Result<RegisterSessionResponse, Refusal>, UseCaseError> {
        let now = Utc::now();

        let Some(mut code) = self
            .login_code_repository
            .latest(user.id, &SESSION_PURPOSES)
            .await?
            .into_iter()
            .filter(|code| code.is_usable(now))
            .max_by_key(|code| (code.created_at(), code.id()))
            .map(|code| code.tried_by(counted_try))
        else {
            return Ok(Err(Refusal::NotCompared));
        };

        if !code.take_try(now) {
            return Ok(Err(Refusal::NotCompared));
        }
        let action =
            ActionPerformed::new(caller, "auth.login_code.attempt", "login_code", code.id())
                .after(login_code::login_code_json(&code))
                .personal_fields(login_code::PERSONAL_FIELDS)
                .subject_ids([user.id]);
        if self
            .login_code_repository
            .record_attempt(&code, &action)
            .await?
            != Attempt::Counted
        {
            return Ok(Err(Refusal::NotCompared));
        }
        if !code.confirm(&self.code_secret, &request.code, now) {
            return Ok(Err(Refusal::Compared));
        }

        let token = random_secret()?;
        let device = match request.device.as_deref().and_then(Secret::parse) {
            Some(device) => device,
            None => random_secret()?,
        };
        let session = Session::new(
            user.id,
            token.hash(),
            request.ip.as_deref(),
            request.user_agent.as_deref(),
        )?
        .with_device(device.hash());
        let events = match code.purpose() {
            LoginCodePurpose::SignUp => vec![EventEnvelope::new(
                caller,
                &UserConfirmed {
                    user_id: user.id,
                    channel: Some(code.channel()),
                },
            )],
            _ => Vec::new(),
        };
        let action = ActionPerformed::new(caller, "auth.session.register", "session", session.id())
            .after(session_json(&session))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user.id]);

        if !self
            .session_repository
            .open(&session, &code, &action, &events)
            .await?
        {
            return Ok(Err(Refusal::Compared));
        }

        Ok(Ok(RegisterSessionResponse {
            data: session,
            token,
            device,
        }))
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use shared_kernel::DomainError;
    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::user_directory::FakeUserDirectory;
    use crate::application::ports::user_directory::DirectoryUser;
    use crate::application::repositories::fakes::login_activity_repository::FakeLoginActivityRepository;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::fixtures::{
        OFFICE, SlowDirectory, ana, anonymous, code_secret, directory_user, lockout_protection,
        tries_from, tries_on,
    };
    use crate::application::usecases::session::list::tests::session_of;
    use crate::enterprise::entities::login_code::{LoginCode, LoginCodeRecord};
    use crate::enterprise::value_objects::login_code::code::Code;

    struct Setup {
        codes: Arc<FakeLoginCodeRepository>,
        sessions: Arc<FakeSessionRepository>,
        usecase: RegisterSessionUseCase,
    }

    fn setup(users: Vec<DirectoryUser>, codes: Vec<LoginCode>) -> Setup {
        let codes = Arc::new(FakeLoginCodeRepository::with(codes));
        let sessions = Arc::new(FakeSessionRepository::new(codes.clone()));
        let usecase = RegisterSessionUseCase::new(
            codes.clone(),
            sessions.clone(),
            Arc::new(FakeUserDirectory::with(users)),
            code_secret(),
        )
        .with_refusal_floor(Duration::ZERO);
        Setup {
            codes,
            sessions,
            usecase,
        }
    }

    fn code_for(user: &DirectoryUser, purpose: LoginCodePurpose, code: &str) -> LoginCode {
        LoginCode::new(
            user.id,
            purpose,
            None,
            Channel::Email,
            user.email.as_ref().unwrap().as_str(),
            code_secret().hash(&Code::parse(code).unwrap()),
        )
        .unwrap()
    }

    fn created_minutes_ago(code: &LoginCode, minutes: i64) -> LoginCode {
        let created_at = code.created_at() - TimeDelta::minutes(minutes);
        LoginCode::restore(LoginCodeRecord {
            id: code.id(),
            user_id: code.user_id(),
            purpose: code.purpose(),
            purge_request_id: code.purge_request_id(),
            channel: code.channel(),
            destination: code.destination().to_string(),
            code_hash: code.code_hash().to_string(),
            attempts: code.attempts(),
            expires_at: created_at + TimeDelta::minutes(10),
            used_at: code.used_at(),
            created_at,
        })
        .unwrap()
    }

    fn request(contact: &str, code: &str) -> RegisterSessionRequest {
        RegisterSessionRequest {
            contact: contact.to_string(),
            code: code.to_string(),
            ip: Some("203.0.113.7".to_string()),
            user_agent: Some("Mozilla/5.0".to_string()),
            device: None,
        }
    }

    fn assert_invalid_code(result: Result<RegisterSessionResponse, UseCaseError>) {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => {
                assert_eq!(code, "invalid_code")
            }
            Err(other) => panic!("expected invalid_code, got {other:?}"),
            Ok(_) => panic!("expected invalid_code, got a session"),
        }
    }

    #[tokio::test]
    async fn opens_a_session_with_the_right_login_code() {
        let user = ana();
        let code = code_for(&user, LoginCodePurpose::Login, "123456");
        let setup = setup(vec![user.clone()], vec![code.clone()]);

        let response = setup
            .usecase
            .handle(&anonymous(), request("ana@example.com", "123456"))
            .await
            .unwrap();

        let session = &response.data;
        assert_eq!(session.user_id(), user.id);
        assert_eq!(session.ip(), Some("203.0.113.7"));
        assert_eq!(session.user_agent(), Some("Mozilla/5.0"));
        assert!(session.token_hash().matches(response.token.as_str()));
        assert_eq!(setup.sessions.stored(session.id()).as_ref(), Some(session));
        assert!(setup.codes.stored(code.id()).unwrap().used_at().is_some());
        assert!(setup.sessions.events().is_empty());
    }

    #[tokio::test]
    async fn a_login_keeps_the_browser_it_came_from_and_names_a_new_one() {
        let kept = random_secret().unwrap();
        for (brought, keeps) in [
            (Some(kept.as_str()), true),
            (Some("malformed"), false),
            (None, false),
        ] {
            let user = ana();
            let setup = setup(
                vec![user.clone()],
                vec![code_for(&user, LoginCodePurpose::Login, "123456")],
            );

            let response = setup
                .usecase
                .handle(
                    &anonymous(),
                    RegisterSessionRequest {
                        device: brought.map(str::to_string),
                        ..request("ana@example.com", "123456")
                    },
                )
                .await
                .unwrap();

            assert_eq!(response.device == kept, keeps, "{brought:?}");
            assert_eq!(response.data.device_hash(), Some(&response.device.hash()));
        }
    }

    #[tokio::test]
    async fn the_contact_may_be_the_phone_of_the_user() {
        let user = ana();
        let setup = setup(
            vec![user.clone()],
            vec![code_for(&user, LoginCodePurpose::Login, "123456")],
        );

        assert!(
            setup
                .usecase
                .handle(&anonymous(), request("(14) 99999-9999", "123456"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_sign_up_code_also_publishes_user_confirmed() {
        let user = directory_user("bia@example.com", "+5514988888888", false);
        let setup = setup(
            vec![user.clone()],
            vec![code_for(&user, LoginCodePurpose::SignUp, "654321")],
        );

        setup
            .usecase
            .handle(&anonymous(), request("bia@example.com", "654321"))
            .await
            .unwrap();

        let events = setup.sessions.events();
        assert_eq!(events.len(), 1);
        let event: UserConfirmed = events[0].decode().unwrap();
        assert_eq!(event.user_id, user.id);
        assert_eq!(event.channel, Some(Channel::Email));
    }

    #[tokio::test]
    async fn ac19_an_unproven_phone_with_any_code_gets_invalid_code() {
        let user = DirectoryUser {
            phone_proven: false,
            ..directory_user("maria@exemplo.com", "+5514988887777", true)
        };
        let code = code_for(&user, LoginCodePurpose::Login, "123456");
        let setup = setup(vec![user], vec![code.clone()]);

        assert_invalid_code(
            setup
                .usecase
                .handle(&anonymous(), request("(14) 98888-7777", "123456"))
                .await,
        );
        assert_eq!(setup.codes.stored(code.id()).unwrap().attempts(), 0);
        assert!(
            setup
                .usecase
                .handle(&anonymous(), request("maria@exemplo.com", "123456"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn ac12_an_unproven_email_with_any_code_gets_invalid_code() {
        let user = DirectoryUser {
            email_proven: false,
            ..directory_user("jose@exemplo.com", "+5514999999999", true)
        };
        let code = code_for(&user, LoginCodePurpose::Login, "123456");
        let setup = setup(vec![user], vec![code.clone()]);

        assert_invalid_code(
            setup
                .usecase
                .handle(&anonymous(), request("jose@exemplo.com", "123456"))
                .await,
        );
        assert_eq!(setup.codes.stored(code.id()).unwrap().attempts(), 0);
        assert!(
            setup
                .usecase
                .handle(&anonymous(), request("(14) 99999-9999", "123456"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn audits_the_session_with_its_personal_fields_and_never_the_token_or_the_browser() {
        let user = ana();
        let setup = setup(
            vec![user.clone()],
            vec![code_for(&user, LoginCodePurpose::Login, "123456")],
        );

        let response = setup
            .usecase
            .handle(&anonymous(), request("ana@example.com", "123456"))
            .await
            .unwrap();

        let action = &setup.sessions.actions()[0];
        assert_eq!(action.action, "auth.session.register");
        assert_eq!(action.entity_id, response.data.id());
        assert_eq!(action.personal_fields, ["/ip", "/user_agent"]);
        assert_eq!(action.subject_ids, [user.id]);
        let after = action.after.as_ref().unwrap().to_string();
        assert!(!after.contains(response.token.as_str()));
        assert!(!after.contains(response.device.as_str()));
        assert!(!after.contains(response.device.hash().as_str()));
        assert!(!after.contains("123456"));
    }

    #[tokio::test]
    async fn a_wrong_code_gets_invalid_code_and_counts_an_attempt() {
        let user = ana();
        let code = code_for(&user, LoginCodePurpose::Login, "123456");
        let setup = setup(vec![user.clone()], vec![code.clone()]);

        assert_invalid_code(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", "000000"))
                .await,
        );

        assert_eq!(setup.codes.stored(code.id()).unwrap().attempts(), 1);
        assert_eq!(setup.codes.actions()[0].action, "auth.login_code.attempt");
        assert!(setup.sessions.all().is_empty());
    }

    #[tokio::test]
    async fn the_right_code_also_counts_as_a_try_before_it_is_compared() {
        let user = ana();
        let code = code_for(&user, LoginCodePurpose::Login, "123456");
        let setup = setup(vec![user.clone()], vec![code.clone()]);

        setup
            .usecase
            .handle(&anonymous(), request("ana@example.com", "123456"))
            .await
            .unwrap();

        let stored = setup.codes.stored(code.id()).unwrap();
        assert_eq!(stored.attempts(), 1);
        assert!(stored.used_at().is_some());
        let actions = setup.codes.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "auth.login_code.attempt");
        assert_eq!(actions[0].subject_ids, [user.id]);
    }

    #[tokio::test]
    async fn the_21st_wrong_try_in_24_hours_is_refused_even_with_the_right_code() {
        let user = ana();
        let code = code_for(&user, LoginCodePurpose::Login, "123456");
        let setup = setup(vec![user.clone()], vec![code.clone()]);
        setup
            .codes
            .add_failed_tries(user.id, 20, Utc::now() - TimeDelta::hours(23));

        assert_invalid_code(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", "123456"))
                .await,
        );

        let stored = setup.codes.stored(code.id()).unwrap();
        assert_eq!(stored.attempts(), 0);
        assert_eq!(stored.used_at(), None);
        assert_eq!(setup.codes.tries().len(), 20);
        assert!(setup.codes.actions().is_empty());
        assert!(setup.sessions.all().is_empty());
    }

    #[tokio::test]
    async fn the_20th_wrong_try_in_24_hours_is_still_compared_and_counted() {
        let user = ana();
        let code = code_for(&user, LoginCodePurpose::Login, "123456");
        let setup = setup(vec![user.clone()], vec![code.clone()]);
        setup
            .codes
            .add_failed_tries(user.id, 19, Utc::now() - TimeDelta::hours(1));

        assert!(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", "123456"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_capped_login_answers_exactly_like_a_wrong_code() {
        let capped_user = ana();
        let other = directory_user("bia@example.com", "+5514988888888", true);
        let setup = setup(
            vec![capped_user.clone(), other.clone()],
            vec![
                code_for(&capped_user, LoginCodePurpose::Login, "123456"),
                code_for(&other, LoginCodePurpose::Login, "123456"),
            ],
        );
        setup
            .codes
            .add_failed_tries(capped_user.id, 20, Utc::now() - TimeDelta::minutes(5));

        let capped = setup
            .usecase
            .handle(&anonymous(), request("ana@example.com", "123456"))
            .await
            .err()
            .unwrap();
        let wrong = setup
            .usecase
            .handle(&anonymous(), request("bia@example.com", "000000"))
            .await
            .err()
            .unwrap();

        match (capped, wrong) {
            (
                UseCaseError::Domain(DomainError::Rule {
                    code: capped_code,
                    message: capped_message,
                }),
                UseCaseError::Domain(DomainError::Rule {
                    code: wrong_code,
                    message: wrong_message,
                }),
            ) => {
                assert_eq!(capped_code, wrong_code);
                assert_eq!(capped_message, wrong_message);
            }
            other => panic!("expected two rules, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_wrong_try_older_than_24_hours_no_longer_counts() {
        let user = ana();
        let setup = setup(
            vec![user.clone()],
            vec![code_for(&user, LoginCodePurpose::Login, "123456")],
        );
        let now = Utc::now();
        setup
            .codes
            .add_failed_tries(user.id, 19, now - TimeDelta::hours(1));
        setup.codes.add_failed_tries(
            user.id,
            1,
            now - TimeDelta::hours(24) - TimeDelta::seconds(1),
        );

        assert!(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", "123456"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn logging_in_forgets_every_try_of_that_code_and_keeps_the_others() {
        let user = ana();
        let code = code_for(&user, LoginCodePurpose::Login, "123456");
        let setup = setup(vec![user.clone()], vec![code.clone()]);
        setup
            .codes
            .add_failed_tries(user.id, 1, Utc::now() - TimeDelta::hours(1));
        assert_invalid_code(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", "000000"))
                .await,
        );

        setup
            .usecase
            .handle(&anonymous(), request("ana@example.com", "123456"))
            .await
            .unwrap();

        let tries = setup.codes.tries();
        assert_eq!(tries.len(), 1);
        assert_eq!(tries[0].user_id, user.id);
        assert_ne!(tries[0].login_code_id, code.id());
    }

    #[tokio::test]
    async fn wrong_tries_on_other_codes_of_the_user_add_up_to_the_cap() {
        let user = ana();
        let setup = setup(
            vec![user.clone()],
            vec![code_for(&user, LoginCodePurpose::Login, "123456")],
        );
        setup
            .codes
            .add_failed_tries(user.id, 19, Utc::now() - TimeDelta::hours(2));
        assert_invalid_code(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", "000000"))
                .await,
        );

        assert_invalid_code(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", "123456"))
                .await,
        );
        assert!(setup.sessions.all().is_empty());
    }

    struct ReadEarly {
        code: LoginCode,
        counted: Arc<FakeLoginCodeRepository>,
    }

    #[async_trait::async_trait]
    impl LoginCodeRepository for ReadEarly {
        async fn latest(
            &self,
            _user_id: Uuid,
            _purposes: &[LoginCodePurpose],
        ) -> Result<Vec<LoginCode>, shared_kernel::RepositoryError> {
            Ok(vec![self.code.clone()])
        }

        async fn latest_of_purge_request(
            &self,
            user_id: Uuid,
            purge_request_id: Uuid,
        ) -> Result<Option<LoginCode>, shared_kernel::RepositoryError> {
            self.counted
                .latest_of_purge_request(user_id, purge_request_id)
                .await
        }

        async fn issue(
            &self,
            code: &LoginCode,
            limits: &[crate::enterprise::entities::login_code::SendLimit],
            action: &ActionPerformed,
            events: &[EventEnvelope],
            inbox: Option<&shared_kernel::events::InboxEntry>,
        ) -> Result<
            crate::application::repositories::traits::login_code_repository::Issue,
            shared_kernel::RepositoryError,
        > {
            self.counted
                .issue(code, limits, action, events, inbox)
                .await
        }

        async fn record_attempt(
            &self,
            code: &LoginCode,
            action: &ActionPerformed,
        ) -> Result<Attempt, shared_kernel::RepositoryError> {
            self.counted.record_attempt(code, action).await
        }

        async fn capped(
            &self,
            user_id: Uuid,
            limits: &[crate::enterprise::entities::login_code::SendLimit],
        ) -> Result<bool, shared_kernel::RepositoryError> {
            self.counted.capped(user_id, limits).await
        }

        async fn confirm(
            &self,
            used_code: &LoginCode,
            action: &ActionPerformed,
            events: &[EventEnvelope],
        ) -> Result<bool, shared_kernel::RepositoryError> {
            self.counted.confirm(used_code, action, events).await
        }
    }

    #[tokio::test]
    async fn a_try_refused_because_others_used_up_the_attempts_is_never_compared() {
        let user = ana();
        let read_early = code_for(&user, LoginCodePurpose::Login, "123456");
        let counted = Arc::new(FakeLoginCodeRepository::with(vec![read_early.clone()]));
        for _ in 0..5 {
            counted
                .record_attempt(
                    &read_early,
                    &ActionPerformed::new(&anonymous(), "test", "login_code", read_early.id()),
                )
                .await
                .unwrap();
        }
        let sessions = Arc::new(FakeSessionRepository::new(counted.clone()));
        let usecase = RegisterSessionUseCase::new(
            Arc::new(ReadEarly {
                code: read_early,
                counted,
            }),
            sessions.clone(),
            Arc::new(FakeUserDirectory::with(vec![user])),
            code_secret(),
        );

        assert_invalid_code(
            usecase
                .handle(&anonymous(), request("ana@example.com", "123456"))
                .await,
        );
        assert!(sessions.all().is_empty());
    }

    #[tokio::test]
    async fn five_wrong_attempts_invalidate_the_code() {
        let user = ana();
        let setup = setup(
            vec![user.clone()],
            vec![code_for(&user, LoginCodePurpose::Login, "123456")],
        );
        for _ in 0..5 {
            assert_invalid_code(
                setup
                    .usecase
                    .handle(&anonymous(), request("ana@example.com", "000000"))
                    .await,
            );
        }

        assert_invalid_code(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", "123456"))
                .await,
        );
        assert!(setup.sessions.all().is_empty());
    }

    #[tokio::test]
    async fn an_unknown_contact_gets_invalid_code() {
        let user = ana();
        let setup = setup(
            vec![user.clone()],
            vec![code_for(&user, LoginCodePurpose::Login, "123456")],
        );

        assert_invalid_code(
            setup
                .usecase
                .handle(&anonymous(), request("ninguem@example.com", "123456"))
                .await,
        );
    }

    #[tokio::test]
    async fn an_expired_code_gets_invalid_code() {
        let user = ana();
        let code = created_minutes_ago(&code_for(&user, LoginCodePurpose::Login, "123456"), 11);
        let setup = setup(vec![user], vec![code]);

        assert_invalid_code(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", "123456"))
                .await,
        );
    }

    #[tokio::test]
    async fn a_code_works_only_once() {
        let user = ana();
        let setup = setup(
            vec![user.clone()],
            vec![code_for(&user, LoginCodePurpose::Login, "123456")],
        );
        setup
            .usecase
            .handle(&anonymous(), request("ana@example.com", "123456"))
            .await
            .unwrap();

        assert_invalid_code(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", "123456"))
                .await,
        );
        assert_eq!(setup.sessions.all().len(), 1);
    }

    #[tokio::test]
    async fn a_newer_code_invalidates_the_previous_one_of_the_same_purpose() {
        let user = ana();
        let old = created_minutes_ago(&code_for(&user, LoginCodePurpose::Login, "111111"), 2);
        let new = code_for(&user, LoginCodePurpose::Login, "222222");
        let setup = setup(vec![user], vec![old, new]);

        assert_invalid_code(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", "111111"))
                .await,
        );
        assert!(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", "222222"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_contact_change_or_company_purge_code_never_opens_a_session() {
        let user = ana();
        let contact_change = LoginCode::new(
            user.id,
            LoginCodePurpose::ContactChange,
            None,
            Channel::Email,
            "ana@example.com",
            code_secret().hash(&Code::parse("123456").unwrap()),
        )
        .unwrap();
        let company_purge = LoginCode::new(
            user.id,
            LoginCodePurpose::CompanyPurge,
            Some(Uuid::now_v7()),
            Channel::Email,
            "ana@example.com",
            code_secret().hash(&Code::parse("654321").unwrap()),
        )
        .unwrap();
        let setup = setup(vec![user], vec![contact_change, company_purge]);

        for code in ["123456", "654321"] {
            assert_invalid_code(
                setup
                    .usecase
                    .handle(&anonymous(), request("ana@example.com", code))
                    .await,
            );
        }
        assert!(setup.sessions.all().is_empty());
    }

    #[tokio::test]
    async fn a_code_of_another_user_gets_invalid_code() {
        let user = ana();
        let other = directory_user("bia@example.com", "+5514988888888", true);
        let setup = setup(
            vec![user, other.clone()],
            vec![code_for(&other, LoginCodePurpose::Login, "123456")],
        );

        assert_invalid_code(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", "123456"))
                .await,
        );
    }

    #[tokio::test]
    async fn rejects_an_invalid_contact() {
        let setup = setup(vec![ana()], vec![]);

        assert!(matches!(
            setup
                .usecase
                .handle(&anonymous(), request("ana@", "123456"))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "contact",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn audits_a_wrong_attempt_without_the_code_and_with_the_destination_as_personal_data() {
        let user = ana();
        let code = code_for(&user, LoginCodePurpose::Login, "123456");
        let setup = setup(vec![user.clone()], vec![code.clone()]);

        let result = setup
            .usecase
            .handle(&anonymous(), request("ana@example.com", "654321"))
            .await;

        assert_invalid_code(result);
        let actions = setup.codes.actions();
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        assert_eq!(action.action, "auth.login_code.attempt");
        assert_eq!(action.entity, "login_code");
        assert_eq!(action.entity_id, code.id());
        assert_eq!(action.personal_fields, ["/destination"]);
        assert_eq!(action.subject_ids, [user.id]);
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["attempts"], 1);
        let text = after.to_string();
        for secret in ["123456", "654321", code.code_hash()] {
            assert!(!text.contains(secret), "{secret}");
        }
        assert!(setup.codes.events().is_empty());
    }

    #[tokio::test]
    async fn an_expired_or_exhausted_code_counts_no_attempt_and_audits_nothing() {
        let user = ana();
        let expired = created_minutes_ago(&code_for(&user, LoginCodePurpose::Login, "123456"), 11);
        let fresh = code_for(&user, LoginCodePurpose::SignUp, "654321");
        let exhausted = LoginCode::restore(LoginCodeRecord {
            id: fresh.id(),
            user_id: fresh.user_id(),
            purpose: fresh.purpose(),
            purge_request_id: None,
            channel: fresh.channel(),
            destination: fresh.destination().to_string(),
            code_hash: fresh.code_hash().to_string(),
            attempts: 5,
            expires_at: fresh.expires_at(),
            used_at: None,
            created_at: fresh.created_at(),
        })
        .unwrap();

        for (code, attempts) in [(expired, 0), (exhausted, 5)] {
            let id = code.id();
            let setup = setup(vec![user.clone()], vec![code]);

            assert_invalid_code(
                setup
                    .usecase
                    .handle(&anonymous(), request("ana@example.com", "000000"))
                    .await,
            );

            assert!(setup.codes.actions().is_empty());
            assert_eq!(setup.codes.stored(id).unwrap().attempts(), attempts);
        }
    }

    #[tokio::test]
    async fn a_wrong_attempt_never_counts_on_a_contact_change_or_company_purge_code() {
        let user = ana();
        let contact_change = LoginCode::new(
            user.id,
            LoginCodePurpose::ContactChange,
            None,
            Channel::Email,
            "novo@example.com",
            code_secret().hash(&Code::parse("123456").unwrap()),
        )
        .unwrap();
        let company_purge = LoginCode::new(
            user.id,
            LoginCodePurpose::CompanyPurge,
            Some(Uuid::now_v7()),
            Channel::Email,
            "ana@example.com",
            code_secret().hash(&Code::parse("654321").unwrap()),
        )
        .unwrap();
        let setup = setup(
            vec![user],
            vec![contact_change.clone(), company_purge.clone()],
        );

        for _ in 0..6 {
            assert_invalid_code(
                setup
                    .usecase
                    .handle(&anonymous(), request("ana@example.com", "000000"))
                    .await,
            );
        }

        assert_eq!(
            setup.codes.stored(contact_change.id()).unwrap().attempts(),
            0
        );
        assert_eq!(
            setup.codes.stored(company_purge.id()).unwrap().attempts(),
            0
        );
        assert!(setup.codes.actions().is_empty());
    }

    #[tokio::test]
    async fn a_session_keeps_no_ip_or_user_agent_when_the_request_has_none() {
        let user = ana();
        let setup = setup(
            vec![user.clone()],
            vec![code_for(&user, LoginCodePurpose::Login, "123456")],
        );

        let response = setup
            .usecase
            .handle(
                &anonymous(),
                RegisterSessionRequest {
                    contact: "ana@example.com".to_string(),
                    code: "123456".to_string(),
                    ip: None,
                    user_agent: None,
                    device: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.ip(), None);
        assert_eq!(response.data.user_agent(), None);
    }

    #[tokio::test]
    async fn a_code_with_surrounding_spaces_is_accepted_and_one_of_other_digits_is_not() {
        let user = ana();
        let setup = setup(
            vec![user.clone()],
            vec![code_for(&user, LoginCodePurpose::Login, "012345")],
        );

        assert_invalid_code(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", "١٢٣٤٥٦"))
                .await,
        );
        assert!(
            setup
                .usecase
                .handle(&anonymous(), request("ana@example.com", " 012345 "))
                .await
                .is_ok()
        );
    }

    const ONE_SECOND: Duration = Duration::from_secs(1);

    fn timed_setup() -> Setup {
        let capped = ana();
        let other = directory_user("bia@example.com", "+5514988888888", true);
        let unproven = DirectoryUser {
            email_proven: false,
            ..directory_user("jose@exemplo.com", "+5514999999999", true)
        };
        let codes = Arc::new(FakeLoginCodeRepository::with(vec![
            code_for(&capped, LoginCodePurpose::Login, "123456"),
            code_for(&other, LoginCodePurpose::Login, "123456"),
            code_for(&unproven, LoginCodePurpose::Login, "123456"),
        ]));
        codes.add_failed_tries(capped.id, 20, Utc::now() - TimeDelta::minutes(5));
        let sessions = Arc::new(FakeSessionRepository::new(codes.clone()));
        let usecase = RegisterSessionUseCase::new(
            codes.clone(),
            sessions.clone(),
            Arc::new(FakeUserDirectory::with(vec![capped, other, unproven])),
            code_secret(),
        );
        Setup {
            codes,
            sessions,
            usecase,
        }
    }

    async fn refusal_of(contact: &str, code: &str) -> (Refusal, usize, Duration) {
        let setup = timed_setup();
        let contact = Contact::parse(contact).unwrap();
        let (refusal, _) = setup
            .usecase
            .open(&anonymous(), &contact, &request(contact.as_str(), code))
            .await
            .unwrap()
            .err()
            .unwrap();
        let dummies = CodeSecret::dummy_comparisons();
        let started = Instant::now();
        let result = setup
            .usecase
            .handle(&anonymous(), request(contact.as_str(), code))
            .await;
        let elapsed = started.elapsed();
        let dummies = CodeSecret::dummy_comparisons() - dummies;
        assert_invalid_code(result);
        (refusal, dummies, elapsed)
    }

    async fn answer_of(contact: &str, code: &str) -> (axum::http::StatusCode, axum::body::Bytes) {
        use axum::response::IntoResponse;

        let response = timed_setup()
            .usecase
            .handle(&anonymous(), request(contact, code))
            .await
            .err()
            .unwrap()
            .into_response();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, body)
    }

    #[tokio::test(start_paused = true)]
    async fn a_refused_login_gives_the_same_status_and_body_whether_the_account_exists_or_not() {
        let unknown = answer_of("ninguem@example.com", "123456").await;
        let unproven = answer_of("jose@exemplo.com", "123456").await;
        let capped = answer_of("ana@example.com", "123456").await;
        let wrong = answer_of("bia@example.com", "000000").await;

        assert_eq!(unknown.0, axum::http::StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(unknown, unproven);
        assert_eq!(unknown, capped);
        assert_eq!(unknown, wrong);
    }

    #[tokio::test(start_paused = true)]
    async fn a_refused_login_takes_exactly_one_second_whether_the_account_exists_or_not() {
        let (_, _, unknown) = refusal_of("ninguem@example.com", "123456").await;
        let (_, _, unproven) = refusal_of("jose@exemplo.com", "123456").await;
        let (_, _, capped) = refusal_of("ana@example.com", "123456").await;
        let (_, _, wrong) = refusal_of("bia@example.com", "000000").await;

        assert_eq!(unknown, ONE_SECOND);
        assert_eq!(unproven, ONE_SECOND);
        assert_eq!(capped, ONE_SECOND);
        assert_eq!(wrong, ONE_SECOND);
    }

    #[tokio::test(start_paused = true)]
    async fn a_login_for_a_contact_without_an_account_waits_one_second_and_hashes_a_dummy_code() {
        let (refusal, dummies, elapsed) = refusal_of("ninguem@example.com", "123456").await;

        assert_eq!(refusal, Refusal::NotCompared);
        assert_eq!(dummies, 1);
        assert_eq!(elapsed, ONE_SECOND);
    }

    #[tokio::test(start_paused = true)]
    async fn a_login_for_an_unproven_email_waits_one_second_and_hashes_a_dummy_code() {
        let (refusal, dummies, elapsed) = refusal_of("jose@exemplo.com", "123456").await;

        assert_eq!(refusal, Refusal::NotCompared);
        assert_eq!(dummies, 1);
        assert_eq!(elapsed, ONE_SECOND);
    }

    #[tokio::test(start_paused = true)]
    async fn a_login_for_a_capped_user_waits_one_second_and_hashes_a_dummy_code() {
        let (refusal, dummies, elapsed) = refusal_of("ana@example.com", "123456").await;

        assert_eq!(refusal, Refusal::NotCompared);
        assert_eq!(dummies, 1);
        assert_eq!(elapsed, ONE_SECOND);
    }

    #[tokio::test(start_paused = true)]
    async fn a_login_with_a_wrong_code_waits_one_second_and_compares_the_real_code() {
        let (refusal, dummies, elapsed) = refusal_of("bia@example.com", "000000").await;

        assert_eq!(refusal, Refusal::Compared);
        assert_eq!(dummies, 0);
        assert_eq!(elapsed, ONE_SECOND);
    }

    #[tokio::test(start_paused = true)]
    async fn a_login_for_a_user_without_a_usable_code_waits_one_second_and_hashes_a_dummy_code() {
        let user = ana();
        let codes = Arc::new(FakeLoginCodeRepository::with(vec![created_minutes_ago(
            &code_for(&user, LoginCodePurpose::Login, "123456"),
            11,
        )]));
        let usecase = RegisterSessionUseCase::new(
            codes.clone(),
            Arc::new(FakeSessionRepository::new(codes)),
            Arc::new(FakeUserDirectory::with(vec![user])),
            code_secret(),
        );

        let dummies = CodeSecret::dummy_comparisons();
        let started = Instant::now();
        let result = usecase
            .handle(&anonymous(), request("ana@example.com", "123456"))
            .await;

        assert_invalid_code(result);
        assert_eq!(started.elapsed(), ONE_SECOND);
        assert_eq!(CodeSecret::dummy_comparisons() - dummies, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_login_with_the_right_code_does_not_wait() {
        let started = Instant::now();
        let result = timed_setup()
            .usecase
            .handle(&anonymous(), request("bia@example.com", "123456"))
            .await;

        assert!(result.is_ok());
        assert!(started.elapsed() < ONE_SECOND);
    }

    #[tokio::test(start_paused = true)]
    async fn the_one_second_wait_is_async_and_never_blocks_the_worker_thread() {
        let setup = timed_setup();

        let refusal = tokio::spawn(async move {
            setup
                .usecase
                .handle(&anonymous(), request("ninguem@example.com", "123456"))
                .await
        });
        tokio::time::sleep(ONE_SECOND / 2).await;
        let finished_halfway = refusal.is_finished();
        let result = refusal.await.unwrap();

        assert!(!finished_halfway);
        assert_invalid_code(result);
    }

    fn protected(
        users: Vec<DirectoryUser>,
        codes: Vec<LoginCode>,
        sessions: Vec<Session>,
        tries: Vec<LoginActivity>,
    ) -> (Setup, Arc<FakeLoginActivityRepository>) {
        let activity = Arc::new(FakeLoginActivityRepository::with(tries, vec![]));
        let codes = FakeLoginCodeRepository::with(codes).protected_by(activity.clone());
        let codes = Arc::new(codes);
        let sessions = Arc::new(FakeSessionRepository::with_codes(codes.clone(), sessions));
        let usecase = RegisterSessionUseCase::new(
            codes.clone(),
            sessions.clone(),
            Arc::new(FakeUserDirectory::with(users)),
            code_secret(),
        )
        .protected_by(lockout_protection(&activity, &sessions));
        let setup = Setup {
            codes,
            sessions,
            usecase,
        };
        (setup, activity)
    }

    #[tokio::test(start_paused = true)]
    async fn wrong_tries_wait_longer_and_longer_for_an_account_and_for_an_unknown_contact_alike() {
        let user = ana();
        for contact in ["ana@example.com", "ninguem@example.com"] {
            let code = code_for(&user, LoginCodePurpose::Login, "123456");
            let (setup, _) = protected(vec![user.clone()], vec![code], vec![], vec![]);

            for seconds in [1, 1, 1, 1, 1, 2, 4, 8, 16, 30, 30] {
                let started = Instant::now();
                let result = setup
                    .usecase
                    .handle(&anonymous(), request(contact, "000000"))
                    .await;

                assert_invalid_code(result);
                assert_eq!(started.elapsed(), ONE_SECOND * seconds, "{contact}");
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_eleventh_wrong_try_of_an_address_waits_whatever_the_contact() {
        let (setup, _) = protected(vec![ana()], vec![], vec![], tries_from(OFFICE, 10));
        let started = Instant::now();

        let result = setup
            .usecase
            .handle(&anonymous(), request("ana@example.com", "000000"))
            .await;

        assert_invalid_code(result);
        assert_eq!(started.elapsed(), ONE_SECOND * 2);
    }

    #[tokio::test(start_paused = true)]
    async fn the_right_code_is_answered_at_once_however_many_wrong_tries_the_account_had() {
        let user = ana();
        let (setup, activity) = protected(
            vec![user.clone()],
            vec![code_for(&user, LoginCodePurpose::Login, "123456")],
            vec![],
            tries_on("ana@example.com", 40),
        );
        setup.codes.add_failed_tries(user.id, 40, Utc::now());
        let started = Instant::now();

        let result = setup
            .usecase
            .handle(&anonymous(), request("ana@example.com", "123456"))
            .await;

        assert!(result.is_ok());
        assert_eq!(started.elapsed(), Duration::ZERO);
        assert_eq!(activity.all().len(), 40);
    }

    #[tokio::test(start_paused = true)]
    async fn from_a_locked_address_no_code_is_compared_and_its_tries_do_not_rise() {
        let user = ana();
        let code = code_for(&user, LoginCodePurpose::Login, "123456");
        let (setup, activity) = protected(
            vec![user],
            vec![code.clone()],
            vec![],
            tries_from(OFFICE, 30),
        );

        for contact in ["ana@example.com", "ninguem@example.com"] {
            let dummies = CodeSecret::dummy_comparisons();
            let started = Instant::now();
            let result = setup
                .usecase
                .handle(&anonymous(), request(contact, "123456"))
                .await;

            assert_invalid_code(result);
            assert_eq!(started.elapsed(), ONE_SECOND * 30, "{contact}");
            assert_eq!(CodeSecret::dummy_comparisons() - dummies, 1, "{contact}");
        }
        assert_eq!(setup.codes.stored(code.id()).unwrap().attempts(), 0);
        assert_eq!(activity.all().len(), 30);

        let elsewhere = RegisterSessionRequest {
            ip: Some("198.51.100.4".to_string()),
            ..request("ana@example.com", "123456")
        };
        assert!(setup.usecase.handle(&anonymous(), elsewhere).await.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn a_browser_that_signed_in_to_the_account_logs_in_from_a_locked_address() {
        let user = ana();
        let (known, made_up) = (random_secret().unwrap(), random_secret().unwrap());
        let (setup, _) = protected(
            vec![user.clone()],
            vec![code_for(&user, LoginCodePurpose::Login, "123456")],
            vec![session_of(user.id).with_device(known.hash())],
            tries_from(OFFICE, 30),
        );
        let with = |device: &Secret| RegisterSessionRequest {
            device: Some(device.as_str().to_string()),
            ..request("ana@example.com", "123456")
        };

        let refused = setup.usecase.handle(&anonymous(), with(&made_up)).await;
        let opened = setup.usecase.handle(&anonymous(), with(&known)).await;

        assert_invalid_code(refused);
        assert!(opened.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn the_wrong_tries_of_others_hold_back_a_new_browser_and_never_a_known_one() {
        let user = ana();
        let known = random_secret().unwrap();
        let session = session_of(user.id).with_device(known.hash());
        let tries = tries_on("ana@example.com", 10);
        let (setup, _) = protected(vec![user], vec![], vec![session], tries);

        for (device, seconds) in [(Some(known.as_str().to_string()), 1), (None, 30)] {
            let started = Instant::now();
            let wrong = RegisterSessionRequest {
                device,
                ..request("ana@example.com", "000000")
            };

            assert_invalid_code(setup.usecase.handle(&anonymous(), wrong).await);
            assert_eq!(started.elapsed(), ONE_SECOND * seconds);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_login_forgets_its_own_try_and_a_known_browser_also_its_wrong_ones() {
        let known = random_secret().unwrap();
        for (device, left) in [(None, 2), (Some(known.as_str().to_string()), 0)] {
            let user = ana();
            let (setup, activity) = protected(
                vec![user.clone()],
                vec![code_for(&user, LoginCodePurpose::Login, "123456")],
                vec![session_of(user.id).with_device(known.hash())],
                vec![],
            );
            let with = |code: &str| RegisterSessionRequest {
                device: device.clone(),
                ..request("ana@example.com", code)
            };
            for wrong in ["000000", "111111"] {
                assert_invalid_code(setup.usecase.handle(&anonymous(), with(wrong)).await);
            }

            assert!(
                setup
                    .usecase
                    .handle(&anonymous(), with("123456"))
                    .await
                    .is_ok()
            );
            assert_eq!(activity.all().len(), left, "{device:?}");
        }
    }

    async fn refused_after(delay: Duration, fails: bool) -> (UseCaseError, Duration) {
        let codes = Arc::new(FakeLoginCodeRepository::default());
        let usecase = RegisterSessionUseCase::new(
            codes.clone(),
            Arc::new(FakeSessionRepository::new(codes)),
            Arc::new(SlowDirectory {
                users: FakeUserDirectory::with(vec![ana()]),
                delay,
                fails,
            }),
            code_secret(),
        );
        let started = Instant::now();
        let error = usecase
            .handle(&anonymous(), request("ana@example.com", "123456"))
            .await
            .err()
            .unwrap();
        (error, started.elapsed())
    }

    #[tokio::test(start_paused = true)]
    async fn a_refusal_slower_than_the_floor_waits_until_its_next_whole_multiple() {
        for (work, answered) in [
            (0, 1000),
            (999, 1000),
            (1000, 1000),
            (1001, 2000),
            (2500, 3000),
        ] {
            let (error, elapsed) = refused_after(Duration::from_millis(work), false).await;

            assert!(matches!(
                error,
                UseCaseError::Domain(DomainError::Rule {
                    code: "invalid_code",
                    ..
                })
            ));
            assert_eq!(
                elapsed,
                Duration::from_millis(answered),
                "{work} ms of work"
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_repository_error_waits_like_a_refusal_and_stays_a_500() {
        use axum::response::IntoResponse;

        for (work, answered) in [(0, 1000), (1001, 2000)] {
            let (error, elapsed) = refused_after(Duration::from_millis(work), true).await;

            assert!(matches!(error, UseCaseError::Repository(_)));
            assert_eq!(
                error.into_response().status(),
                axum::http::StatusCode::INTERNAL_SERVER_ERROR
            );
            assert_eq!(
                elapsed,
                Duration::from_millis(answered),
                "{work} ms of work"
            );
        }
    }
}
