use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, ContactChangeConfirmed, EventEnvelope};
use shared_kernel::value_objects::{Email, LoginCodePurpose, Phone};
use shared_kernel::{Caller, UseCaseError};
use tokio::time::Instant;
use uuid::Uuid;

use super::{PERSONAL_FIELDS, login_code_json, too_many_attempts, without_code};
use crate::application::repositories::traits::login_code_repository::{
    Attempt, LoginCodeRepository,
};
use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::application::usecases::lockout_protection::LockoutProtection;
use crate::enterprise::entities::login_code::{LoginCode, invalid_code};
use crate::enterprise::value_objects::contact::Contact;
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewContact {
    Email(String),
    Phone(String),
}

pub struct ConfirmContactChangeRequest {
    pub contact: NewContact,
    pub code: String,
    pub current_session_id: Uuid,
    pub ip: Option<String>,
    pub device: Option<String>,
}

pub struct ConfirmContactChangeResponse {
    pub data: LoginCode,
}

pub struct ConfirmContactChangeUseCase {
    login_code_repository: Arc<dyn LoginCodeRepository>,
    session_repository: Arc<dyn SessionRepository>,
    code_secret: CodeSecret,
    lockout_protection: Option<Arc<LockoutProtection>>,
}

impl ConfirmContactChangeUseCase {
    pub fn new(
        login_code_repository: Arc<dyn LoginCodeRepository>,
        session_repository: Arc<dyn SessionRepository>,
        code_secret: CodeSecret,
    ) -> Self {
        Self {
            login_code_repository,
            session_repository,
            code_secret,
            lockout_protection: None,
        }
    }

    pub fn protected_by(mut self, lockout_protection: Option<Arc<LockoutProtection>>) -> Self {
        self.lockout_protection = lockout_protection;
        self
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: ConfirmContactChangeRequest,
    ) -> Result<ConfirmContactChangeResponse, UseCaseError> {
        let started = Instant::now();
        let user_id = caller.require_user()?;
        let contact = match &request.contact {
            NewContact::Email(value) => Contact::Email(Email::new(value)?),
            NewContact::Phone(value) => Contact::Phone(Phone::new(value)?),
        };
        let now = Utc::now();
        let (ip, device) = (request.ip.as_deref(), request.device.as_deref());

        let Some(code) = self
            .login_code_repository
            .latest(user_id, &[LoginCodePurpose::ContactChange])
            .await?
            .into_iter()
            .filter(|code| code.is_usable(now))
            .max_by_key(|code| (code.created_at(), code.id()))
            .filter(|code| {
                code.channel() == contact.channel() && code.destination() == contact.as_str()
            })
        else {
            if let Some(protection) = &self.lockout_protection {
                protection.refuse_if_locked(user_id, ip, device).await?;
            }
            return Err(without_code(self.login_code_repository.as_ref(), user_id).await);
        };
        let Some(protection) = &self.lockout_protection else {
            return self.confirm(caller, code, &request, now).await;
        };

        let (counted_try, delay) = protection.count_confirmation(user_id, ip, device).await?;
        let code = code.tried_by(Some(counted_try));
        let confirmed = self.confirm(caller, code, &request, now).await;
        if confirmed.is_err() {
            protection
                .wait_out(started, delay, "contact change refusal")
                .await;
        }
        confirmed
    }

    async fn confirm(
        &self,
        caller: &Caller,
        mut code: LoginCode,
        request: &ConfirmContactChangeRequest,
        now: DateTime<Utc>,
    ) -> Result<ConfirmContactChangeResponse, UseCaseError> {
        let user_id = code.user_id();
        if !code.take_try(now) {
            return Err(invalid_code().into());
        }
        let attempt =
            ActionPerformed::new(caller, "auth.login_code.attempt", "login_code", code.id())
                .after(login_code_json(&code))
                .personal_fields(PERSONAL_FIELDS)
                .subject_ids([user_id]);
        match self
            .login_code_repository
            .record_attempt(&code, &attempt)
            .await?
        {
            Attempt::Counted => {}
            Attempt::Capped => return Err(too_many_attempts()),
            Attempt::Refused => return Err(invalid_code().into()),
        }
        if !code.confirm(&self.code_secret, &request.code, now) {
            return Err(invalid_code().into());
        }

        let action = ActionPerformed::new(
            caller,
            "auth.login_code.confirm_contact_change",
            "login_code",
            code.id(),
        )
        .after(login_code_json(&code))
        .personal_fields(PERSONAL_FIELDS)
        .subject_ids([user_id]);
        let event = EventEnvelope::new(
            caller,
            &ContactChangeConfirmed {
                user_id,
                channel: code.channel(),
                destination: code.destination().to_string(),
            },
        );
        if !self
            .session_repository
            .confirm_contact_change(&code, request.current_session_id, now, &action, &[event])
            .await?
        {
            return Err(invalid_code().into());
        }

        Ok(ConfirmContactChangeResponse { data: code })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use shared_kernel::value_objects::Channel;
    use shared_kernel::{CallerKind, DomainError};

    use super::*;
    use crate::application::repositories::fakes::login_activity_repository::FakeLoginActivityRepository;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::fixtures::{
        OFFICE, code_secret, confirmations_of, lockout_protection, sent_hours_ago, tries_from,
        user_caller,
    };
    use crate::application::usecases::session::list::tests::session_of;
    use crate::enterprise::entities::login_activity::LoginActivity;
    use crate::enterprise::entities::login_code::LoginCodeRecord;
    use crate::enterprise::entities::session::Session;
    use crate::enterprise::value_objects::login_code::code::Code;

    struct Setup {
        codes: Arc<FakeLoginCodeRepository>,
        sessions: Arc<FakeSessionRepository>,
        usecase: ConfirmContactChangeUseCase,
    }

    fn setup(codes: Vec<LoginCode>, sessions: Vec<Session>) -> Setup {
        let codes = Arc::new(FakeLoginCodeRepository::with(codes));
        let sessions = Arc::new(FakeSessionRepository::with_codes(codes.clone(), sessions));
        Setup {
            usecase: ConfirmContactChangeUseCase::new(
                codes.clone(),
                sessions.clone(),
                code_secret(),
            ),
            codes,
            sessions,
        }
    }

    fn code_of(
        user_id: Uuid,
        purpose: LoginCodePurpose,
        channel: Channel,
        destination: &str,
        code: &str,
    ) -> LoginCode {
        LoginCode::new(
            user_id,
            purpose,
            None,
            channel,
            destination,
            code_secret().hash(&Code::parse(code).unwrap()),
        )
        .unwrap()
    }

    fn email_code(user_id: Uuid, destination: &str, code: &str) -> LoginCode {
        code_of(
            user_id,
            LoginCodePurpose::ContactChange,
            Channel::Email,
            destination,
            code,
        )
    }

    fn created_minutes_ago(code: &LoginCode, minutes: i64) -> LoginCode {
        let created_at = code.created_at() - TimeDelta::minutes(minutes);
        LoginCode::restore(LoginCodeRecord {
            id: code.id(),
            user_id: code.user_id(),
            purpose: code.purpose(),
            purge_request_id: None,
            channel: code.channel(),
            destination: code.destination().to_string(),
            code_hash: code.code_hash().to_string(),
            attempts: code.attempts(),
            expires_at: created_at + TimeDelta::minutes(10),
            used_at: None,
            created_at,
        })
        .unwrap()
    }

    fn email(value: &str, code: &str, current: &Session) -> ConfirmContactChangeRequest {
        ConfirmContactChangeRequest {
            contact: NewContact::Email(value.to_string()),
            code: code.to_string(),
            current_session_id: current.id(),
            ip: Some(OFFICE.to_string()),
            device: None,
        }
    }

    fn assert_invalid_code(result: Result<ConfirmContactChangeResponse, UseCaseError>) {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "invalid_code");
                assert_eq!(
                    message,
                    "Código incorreto ou vencido. Confira os números ou peça um novo código."
                );
            }
            Err(other) => panic!("expected invalid_code, got {other:?}"),
            Ok(_) => panic!("expected invalid_code, got a confirmation"),
        }
    }

    fn assert_too_many_attempts(result: Result<ConfirmContactChangeResponse, UseCaseError>) {
        match result {
            Err(UseCaseError::RateLimited { code, message }) => {
                assert_eq!(code, "too_many_attempts");
                assert_eq!(message, "Muitas tentativas. Tente de novo mais tarde.");
            }
            Err(other) => panic!("expected too_many_attempts, got {other:?}"),
            Ok(_) => panic!("expected too_many_attempts, got a confirmation"),
        }
    }

    fn protected(
        code: &LoginCode,
        current: &Session,
        tries: Vec<LoginActivity>,
    ) -> (Setup, Arc<FakeLoginActivityRepository>) {
        let activity = Arc::new(FakeLoginActivityRepository::with(tries, vec![]));
        let codes =
            FakeLoginCodeRepository::with(vec![code.clone()]).protected_by(activity.clone());
        let codes = Arc::new(codes);
        let sessions = FakeSessionRepository::with_codes(codes.clone(), vec![current.clone()]);
        let sessions = Arc::new(sessions);
        let usecase =
            ConfirmContactChangeUseCase::new(codes.clone(), sessions.clone(), code_secret())
                .protected_by(lockout_protection(&activity, &sessions));
        let setup = Setup {
            codes,
            sessions,
            usecase,
        };
        (setup, activity)
    }

    #[tokio::test(start_paused = true)]
    async fn from_the_sixth_wrong_try_on_a_refusal_waits_and_the_right_code_never_does() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let code = email_code(user_id, "nova@example.com", "123456");
        let (setup, activity) = protected(&code, &current, confirmations_of(user_id, 4));
        setup.codes.add_failed_tries(user_id, 20, Utc::now());
        let caller = user_caller(user_id);

        for (wrong, seconds) in [("000000", 0), ("111111", 2), ("222222", 4)] {
            let started = Instant::now();
            let refused = setup
                .usecase
                .handle(&caller, email("nova@example.com", wrong, &current))
                .await;

            assert_invalid_code(refused);
            assert_eq!(started.elapsed().as_secs(), seconds, "{wrong}");
        }
        let started = Instant::now();
        let confirmed = setup
            .usecase
            .handle(&caller, email("nova@example.com", "123456", &current))
            .await;

        assert!(confirmed.is_ok());
        assert!(started.elapsed().is_zero());
        assert_eq!(activity.all().len(), 7);
    }

    #[tokio::test(start_paused = true)]
    async fn a_locked_address_gets_too_many_attempts_at_once_whatever_the_contact() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let code = email_code(user_id, "nova@example.com", "123456");
        let (setup, activity) = protected(&code, &current, tries_from(OFFICE, 30));
        let started = Instant::now();

        for contact in ["nova@example.com", "outra@example.com"] {
            let refused = setup
                .usecase
                .handle(&user_caller(user_id), email(contact, "123456", &current))
                .await;

            assert_too_many_attempts(refused);
        }

        assert!(started.elapsed().is_zero());
        assert_eq!(setup.codes.stored(code.id()).unwrap().attempts(), 0);
        assert_eq!(activity.all().len(), 30);
    }

    #[tokio::test(start_paused = true)]
    async fn a_contact_other_than_the_one_the_code_went_to_counts_nothing() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let code = email_code(user_id, "nova@example.com", "123456");
        let (setup, activity) = protected(&code, &current, vec![]);

        for _ in 0..10 {
            let refused = setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    email("outra@example.com", "123456", &current),
                )
                .await;

            assert_invalid_code(refused);
        }

        assert!(activity.all().is_empty());
        assert_eq!(setup.codes.stored(code.id()).unwrap().attempts(), 0);
    }

    #[tokio::test]
    async fn the_21st_wrong_try_in_24_hours_gets_too_many_attempts_even_with_the_right_code() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let code = email_code(user_id, "nova@example.com", "123456");
        let setup = setup(vec![code.clone()], vec![current.clone()]);
        setup
            .codes
            .add_failed_tries(user_id, 20, Utc::now() - TimeDelta::hours(23));

        assert_too_many_attempts(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    email("nova@example.com", "123456", &current),
                )
                .await,
        );

        let stored = setup.codes.stored(code.id()).unwrap();
        assert_eq!((stored.attempts(), stored.used_at()), (0, None));
        assert!(setup.sessions.events().is_empty());
        assert!(setup.codes.actions().is_empty());
    }

    #[tokio::test]
    async fn a_capped_user_without_a_matching_code_gets_too_many_attempts() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let setup = setup(
            vec![email_code(user_id, "nova@example.com", "123456")],
            vec![current.clone()],
        );
        setup
            .codes
            .add_failed_tries(user_id, 20, Utc::now() - TimeDelta::hours(1));

        assert_too_many_attempts(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    email("outra@example.com", "123456", &current),
                )
                .await,
        );
    }

    #[tokio::test]
    async fn the_cap_lifts_once_the_wrong_tries_are_older_than_24_hours() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let setup = setup(
            vec![email_code(user_id, "nova@example.com", "123456")],
            vec![current.clone()],
        );
        let now = Utc::now();
        setup
            .codes
            .add_failed_tries(user_id, 19, now - TimeDelta::hours(12));
        setup.codes.add_failed_tries(
            user_id,
            1,
            now - TimeDelta::hours(24) - TimeDelta::seconds(1),
        );

        assert!(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    email("nova@example.com", "123456", &current),
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_user_at_the_send_cap_without_a_code_for_the_contact_gets_too_many_attempts() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let setup = setup(
            (1..=20)
                .map(|hours| sent_hours_ago(user_id, hours))
                .collect(),
            vec![current.clone()],
        );

        assert_too_many_attempts(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    email("nova@example.com", "123456", &current),
                )
                .await,
        );
    }

    #[tokio::test]
    async fn the_send_cap_does_not_block_a_code_sent_before_it() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let mut codes: Vec<LoginCode> = (1..=19)
            .map(|hours| sent_hours_ago(user_id, hours))
            .collect();
        codes.push(email_code(user_id, "nova@example.com", "123456"));
        let setup = setup(codes, vec![current.clone()]);

        assert!(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    email("nova@example.com", "123456", &current),
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn confirming_forgets_every_try_of_that_code_and_keeps_the_others() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let code = email_code(user_id, "nova@example.com", "123456");
        let setup = setup(vec![code.clone()], vec![current.clone()]);
        setup
            .codes
            .add_failed_tries(user_id, 1, Utc::now() - TimeDelta::hours(1));
        for _ in 0..2 {
            assert_invalid_code(
                setup
                    .usecase
                    .handle(
                        &user_caller(user_id),
                        email("nova@example.com", "000000", &current),
                    )
                    .await,
            );
        }

        setup
            .usecase
            .handle(
                &user_caller(user_id),
                email("nova@example.com", "123456", &current),
            )
            .await
            .unwrap();

        let tries = setup.codes.tries();
        assert_eq!(tries.len(), 1);
        assert!(
            tries
                .iter()
                .all(|code_try| code_try.user_id == user_id && code_try.login_code_id != code.id())
        );
        assert_eq!(setup.codes.stored(code.id()).unwrap().attempts(), 3);
    }

    #[tokio::test]
    async fn a_contact_other_than_the_code_one_counts_no_try_towards_the_cap() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let setup = setup(
            vec![email_code(user_id, "nova@example.com", "123456")],
            vec![current.clone()],
        );

        assert_invalid_code(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    email("outra@example.com", "123456", &current),
                )
                .await,
        );

        assert!(setup.codes.tries().is_empty());
    }

    #[tokio::test]
    async fn a_wrong_try_is_recorded_for_the_user_and_the_code() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let code = email_code(user_id, "nova@example.com", "123456");
        let setup = setup(vec![code.clone()], vec![current.clone()]);

        assert_invalid_code(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    email("nova@example.com", "000000", &current),
                )
                .await,
        );

        let tries = setup.codes.tries();
        assert_eq!(tries.len(), 1);
        assert_eq!(
            (tries[0].user_id, tries[0].login_code_id),
            (user_id, code.id())
        );
    }

    #[tokio::test]
    async fn confirms_the_code_ends_the_other_sessions_and_keeps_the_current_one() {
        let user_id = Uuid::now_v7();
        let (current, other, stranger) = (
            session_of(user_id),
            session_of(user_id),
            session_of(Uuid::now_v7()),
        );
        let code = email_code(user_id, "nova@example.com", "123456");
        let setup = setup(
            vec![code.clone()],
            vec![current.clone(), other.clone(), stranger.clone()],
        );

        let confirmed = setup
            .usecase
            .handle(
                &user_caller(user_id),
                email("nova@example.com", "123456", &current),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(confirmed.id(), code.id());
        assert!(setup.codes.stored(code.id()).unwrap().used_at().is_some());
        assert_eq!(
            setup.sessions.stored(current.id()).unwrap().ended_at(),
            None
        );
        assert!(
            setup
                .sessions
                .stored(other.id())
                .unwrap()
                .ended_at()
                .is_some()
        );
        assert_eq!(
            setup.sessions.stored(stranger.id()).unwrap().ended_at(),
            None
        );
    }

    #[tokio::test]
    async fn publishes_contact_change_confirmed_with_the_new_contact() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let setup = setup(
            vec![email_code(user_id, "nova@example.com", "123456")],
            vec![current.clone()],
        );

        setup
            .usecase
            .handle(
                &user_caller(user_id),
                email(" Nova@Example.com ", "123456", &current),
            )
            .await
            .unwrap();

        let events = setup.sessions.events();
        assert_eq!(events.len(), 1);
        let event: ContactChangeConfirmed = events[0].decode().unwrap();
        assert_eq!(event.user_id, user_id);
        assert_eq!(event.channel, Channel::Email);
        assert_eq!(event.destination, "nova@example.com");
    }

    #[tokio::test]
    async fn a_new_phone_is_confirmed_with_the_masked_number() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let setup = setup(
            vec![code_of(
                user_id,
                LoginCodePurpose::ContactChange,
                Channel::WhatsApp,
                "+5514977776666",
                "123456",
            )],
            vec![current.clone()],
        );

        setup
            .usecase
            .handle(
                &user_caller(user_id),
                ConfirmContactChangeRequest {
                    contact: NewContact::Phone("(14) 97777-6666".to_string()),
                    code: "123456".to_string(),
                    current_session_id: current.id(),
                    ip: None,
                    device: None,
                },
            )
            .await
            .unwrap();

        let event: ContactChangeConfirmed = setup.sessions.events()[0].decode().unwrap();
        assert_eq!(event.channel, Channel::WhatsApp);
        assert_eq!(event.destination, "+5514977776666");
    }

    #[tokio::test]
    async fn audits_the_confirmation_without_the_code() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let code = email_code(user_id, "nova@example.com", "123456");
        let setup = setup(vec![code.clone()], vec![current.clone()]);

        setup
            .usecase
            .handle(
                &user_caller(user_id),
                email("nova@example.com", "123456", &current),
            )
            .await
            .unwrap();

        let actions = setup.sessions.actions();
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        assert_eq!(action.action, "auth.login_code.confirm_contact_change");
        assert_eq!(action.entity, "login_code");
        assert_eq!(action.entity_id, code.id());
        assert_eq!(action.personal_fields, ["/destination"]);
        assert_eq!(action.subject_ids, [user_id]);
        assert_eq!(action.company_id, None);
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["destination"], "nova@example.com");
        assert!(!after["used_at"].is_null());
        let text = serde_json::to_string(action).unwrap();
        assert!(!text.contains("123456"));
        assert!(!text.contains(code.code_hash()));
        assert_eq!(setup.codes.actions()[0].action, "auth.login_code.attempt");
    }

    #[tokio::test]
    async fn a_wrong_code_is_invalid_code_counts_an_attempt_and_ends_nothing() {
        let user_id = Uuid::now_v7();
        let (current, other) = (session_of(user_id), session_of(user_id));
        let code = email_code(user_id, "nova@example.com", "123456");
        let setup = setup(vec![code.clone()], vec![current.clone(), other.clone()]);

        assert_invalid_code(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    email("nova@example.com", "654321", &current),
                )
                .await,
        );

        let stored = setup.codes.stored(code.id()).unwrap();
        assert_eq!(stored.attempts(), 1);
        assert_eq!(stored.used_at(), None);
        assert_eq!(setup.sessions.stored(other.id()).unwrap().ended_at(), None);
        assert!(setup.sessions.events().is_empty());
    }

    #[tokio::test]
    async fn an_expired_code_is_invalid_code() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let code = created_minutes_ago(&email_code(user_id, "nova@example.com", "123456"), 11);
        let setup = setup(vec![code], vec![current.clone()]);

        assert_invalid_code(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    email("nova@example.com", "123456", &current),
                )
                .await,
        );
        assert!(setup.sessions.events().is_empty());
    }

    #[tokio::test]
    async fn after_five_wrong_attempts_even_the_right_code_stops_working() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let code = email_code(user_id, "nova@example.com", "123456");
        let setup = setup(vec![code.clone()], vec![current.clone()]);
        let caller = user_caller(user_id);

        for _ in 0..5 {
            assert_invalid_code(
                setup
                    .usecase
                    .handle(&caller, email("nova@example.com", "000000", &current))
                    .await,
            );
        }

        assert_invalid_code(
            setup
                .usecase
                .handle(&caller, email("nova@example.com", "123456", &current))
                .await,
        );
        assert_eq!(setup.codes.stored(code.id()).unwrap().attempts(), 5);
        assert!(setup.sessions.events().is_empty());
    }

    #[tokio::test]
    async fn a_code_works_only_once() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let setup = setup(
            vec![email_code(user_id, "nova@example.com", "123456")],
            vec![current.clone()],
        );
        let caller = user_caller(user_id);

        setup
            .usecase
            .handle(&caller, email("nova@example.com", "123456", &current))
            .await
            .unwrap();

        assert_invalid_code(
            setup
                .usecase
                .handle(&caller, email("nova@example.com", "123456", &current))
                .await,
        );
        assert_eq!(setup.sessions.events().len(), 1);
    }

    #[tokio::test]
    async fn the_code_of_an_earlier_request_stops_working_once_a_newer_one_is_sent() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let older = created_minutes_ago(&email_code(user_id, "primeira@example.com", "111111"), 2);
        let newer = email_code(user_id, "segunda@example.com", "222222");
        let setup = setup(vec![older, newer], vec![current.clone()]);
        let caller = user_caller(user_id);

        assert_invalid_code(
            setup
                .usecase
                .handle(&caller, email("primeira@example.com", "111111", &current))
                .await,
        );
        setup
            .usecase
            .handle(&caller, email("segunda@example.com", "222222", &current))
            .await
            .unwrap();

        let event: ContactChangeConfirmed = setup.sessions.events()[0].decode().unwrap();
        assert_eq!(event.destination, "segunda@example.com");
    }

    #[tokio::test]
    async fn a_contact_other_than_the_one_the_code_went_to_is_invalid_code() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let code = email_code(user_id, "nova@example.com", "123456");
        let setup = setup(vec![code.clone()], vec![current.clone()]);

        assert_invalid_code(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    email("outra@example.com", "123456", &current),
                )
                .await,
        );
        assert_eq!(setup.codes.stored(code.id()).unwrap().attempts(), 0);
    }

    #[tokio::test]
    async fn a_login_or_sign_up_code_never_confirms_a_contact_change() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let setup = setup(
            vec![
                code_of(
                    user_id,
                    LoginCodePurpose::Login,
                    Channel::Email,
                    "nova@example.com",
                    "123456",
                ),
                code_of(
                    user_id,
                    LoginCodePurpose::SignUp,
                    Channel::Email,
                    "nova@example.com",
                    "654321",
                ),
            ],
            vec![current.clone()],
        );

        for code in ["123456", "654321"] {
            assert_invalid_code(
                setup
                    .usecase
                    .handle(
                        &user_caller(user_id),
                        email("nova@example.com", code, &current),
                    )
                    .await,
            );
        }
        assert!(setup.sessions.events().is_empty());
    }

    #[tokio::test]
    async fn a_company_purge_code_never_confirms_a_contact_change() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let other = session_of(user_id);
        let purge = LoginCode::new(
            user_id,
            LoginCodePurpose::CompanyPurge,
            Some(Uuid::now_v7()),
            Channel::Email,
            "nova@example.com",
            code_secret().hash(&Code::parse("123456").unwrap()),
        )
        .unwrap();
        let setup = setup(vec![purge.clone()], vec![current.clone(), other.clone()]);

        assert_invalid_code(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    email("nova@example.com", "123456", &current),
                )
                .await,
        );

        let stored = setup.codes.stored(purge.id()).unwrap();
        assert_eq!((stored.attempts(), stored.used_at()), (0, None));
        assert_eq!(setup.sessions.stored(other.id()).unwrap().ended_at(), None);
        assert!(setup.sessions.events().is_empty());
        assert!(setup.codes.actions().is_empty());
    }

    #[tokio::test]
    async fn an_older_code_is_not_revived_when_the_newest_one_was_already_used() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let older = created_minutes_ago(&email_code(user_id, "primeira@example.com", "111111"), 2);
        let newest = email_code(user_id, "segunda@example.com", "222222");
        let setup = setup(vec![older, newest], vec![current.clone()]);
        let caller = user_caller(user_id);
        setup
            .usecase
            .handle(&caller, email("segunda@example.com", "222222", &current))
            .await
            .unwrap();

        assert_invalid_code(
            setup
                .usecase
                .handle(&caller, email("primeira@example.com", "111111", &current))
                .await,
        );
        assert_eq!(setup.sessions.events().len(), 1);
    }

    #[tokio::test]
    async fn a_newer_login_code_does_not_replace_the_contact_change_code() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let change = created_minutes_ago(&email_code(user_id, "nova@example.com", "123456"), 1);
        let login = code_of(
            user_id,
            LoginCodePurpose::Login,
            Channel::Email,
            "ana@example.com",
            "654321",
        );
        let setup = setup(vec![change.clone(), login.clone()], vec![current.clone()]);

        setup
            .usecase
            .handle(
                &user_caller(user_id),
                email("nova@example.com", "123456", &current),
            )
            .await
            .unwrap();

        assert!(setup.codes.stored(change.id()).unwrap().used_at().is_some());
        assert_eq!(setup.codes.stored(login.id()).unwrap().used_at(), None);
    }

    #[tokio::test]
    async fn a_mismatched_contact_does_not_spend_the_code_or_its_attempts() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let code = email_code(user_id, "nova@example.com", "123456");
        let setup = setup(vec![code.clone()], vec![current.clone()]);
        let caller = user_caller(user_id);

        for _ in 0..6 {
            assert_invalid_code(
                setup
                    .usecase
                    .handle(&caller, email("outra@example.com", "123456", &current))
                    .await,
            );
        }

        setup
            .usecase
            .handle(&caller, email("nova@example.com", "123456", &current))
            .await
            .unwrap();
        assert_eq!(setup.codes.stored(code.id()).unwrap().attempts(), 1);
    }

    #[tokio::test]
    async fn the_code_of_another_user_is_invalid_code() {
        let (user_id, other_id) = (Uuid::now_v7(), Uuid::now_v7());
        let current = session_of(user_id);
        let setup = setup(
            vec![email_code(other_id, "nova@example.com", "123456")],
            vec![current.clone()],
        );

        assert_invalid_code(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    email("nova@example.com", "123456", &current),
                )
                .await,
        );
    }

    #[tokio::test]
    async fn an_invalid_email_is_invalid_on_the_email_field() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let setup = setup(vec![], vec![current.clone()]);

        assert!(matches!(
            setup
                .usecase
                .handle(&user_caller(user_id), email("nova@", "123456", &current))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "email",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_a_logged_in_user_confirms_a_contact_change() {
        let user_id = Uuid::now_v7();
        let current = session_of(user_id);
        let setup = setup(
            vec![email_code(user_id, "nova@example.com", "123456")],
            vec![current.clone()],
        );

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &Caller::new(None, CallerKind::Anonymous),
                    email("nova@example.com", "123456", &current)
                )
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
        assert!(matches!(
            setup
                .usecase
                .handle(
                    &Caller::new(None, CallerKind::Integration(Uuid::now_v7())),
                    email("nova@example.com", "123456", &current)
                )
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(setup.codes.actions().is_empty());
    }
}
