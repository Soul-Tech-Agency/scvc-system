use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, CompanyPurgeConfirmed, EventEnvelope};
use shared_kernel::{Caller, UseCaseError};
use tokio::time::Instant;
use uuid::Uuid;

use super::{PERSONAL_FIELDS, login_code_json, too_many_attempts, without_code};
use crate::application::repositories::traits::login_code_repository::{
    Attempt, LoginCodeRepository,
};
use crate::application::usecases::lockout_protection::LockoutProtection;
use crate::enterprise::entities::login_code::{LoginCode, invalid_code};
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;

pub struct ConfirmCompanyPurgeRequest {
    pub purge_request_id: Uuid,
    pub code: String,
    pub ip: Option<String>,
    pub device: Option<String>,
}

pub struct ConfirmCompanyPurgeResponse {
    pub data: LoginCode,
}

pub struct ConfirmCompanyPurgeUseCase {
    login_code_repository: Arc<dyn LoginCodeRepository>,
    code_secret: CodeSecret,
    lockout_protection: Option<Arc<LockoutProtection>>,
}

impl ConfirmCompanyPurgeUseCase {
    pub fn new(
        login_code_repository: Arc<dyn LoginCodeRepository>,
        code_secret: CodeSecret,
    ) -> Self {
        Self {
            login_code_repository,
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
        request: ConfirmCompanyPurgeRequest,
    ) -> Result<ConfirmCompanyPurgeResponse, UseCaseError> {
        let started = Instant::now();
        let user_id = caller.require_user()?;
        let now = Utc::now();
        let (ip, device) = (request.ip.as_deref(), request.device.as_deref());

        let Some(code) = self
            .login_code_repository
            .latest_of_purge_request(user_id, request.purge_request_id)
            .await?
            .filter(|code| code.is_usable(now))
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
                .wait_out(started, delay, "company purge refusal")
                .await;
        }
        confirmed
    }

    async fn confirm(
        &self,
        caller: &Caller,
        mut code: LoginCode,
        request: &ConfirmCompanyPurgeRequest,
        now: DateTime<Utc>,
    ) -> Result<ConfirmCompanyPurgeResponse, UseCaseError> {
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
            "auth.login_code.confirm_company_purge",
            "login_code",
            code.id(),
        )
        .after(login_code_json(&code))
        .personal_fields(PERSONAL_FIELDS)
        .subject_ids([user_id]);
        let event = EventEnvelope::new(
            caller,
            &CompanyPurgeConfirmed {
                purge_request_id: request.purge_request_id,
                user_id,
            },
        );
        if !self
            .login_code_repository
            .confirm(&code, &action, &[event])
            .await?
        {
            return Err(invalid_code().into());
        }

        Ok(ConfirmCompanyPurgeResponse { data: code })
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use chrono::TimeDelta;
    use shared_kernel::events::InboxEntry;
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};
    use shared_kernel::{CallerKind, DomainError, RepositoryError};

    use super::*;
    use crate::application::repositories::fakes::login_activity_repository::FakeLoginActivityRepository;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::traits::login_code_repository::Issue;
    use crate::application::usecases::fixtures::{
        OFFICE, code_secret, confirmations_of, lockout_protection, sent_hours_ago, tries_from,
        user_caller,
    };
    use crate::enterprise::entities::login_activity::LoginActivity;
    use crate::enterprise::entities::login_code::{LoginCodeRecord, SendLimit};
    use crate::enterprise::value_objects::login_code::code::Code;

    struct Setup {
        codes: Arc<FakeLoginCodeRepository>,
        usecase: ConfirmCompanyPurgeUseCase,
    }

    fn setup(codes: Vec<LoginCode>) -> Setup {
        let codes = Arc::new(FakeLoginCodeRepository::with(codes));
        Setup {
            usecase: ConfirmCompanyPurgeUseCase::new(codes.clone(), code_secret()),
            codes,
        }
    }

    fn code_of(
        user_id: Uuid,
        purpose: LoginCodePurpose,
        purge_request_id: Option<Uuid>,
        code: &str,
    ) -> LoginCode {
        LoginCode::new(
            user_id,
            purpose,
            purge_request_id,
            Channel::Email,
            "ana@example.com",
            code_secret().hash(&Code::parse(code).unwrap()),
        )
        .unwrap()
    }

    fn purge_code(user_id: Uuid, purge_request_id: Uuid, code: &str) -> LoginCode {
        code_of(
            user_id,
            LoginCodePurpose::CompanyPurge,
            Some(purge_request_id),
            code,
        )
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
            used_at: None,
            created_at,
        })
        .unwrap()
    }

    fn confirmation(purge_request_id: Uuid, code: &str) -> ConfirmCompanyPurgeRequest {
        ConfirmCompanyPurgeRequest {
            purge_request_id,
            code: code.to_string(),
            ip: Some(OFFICE.to_string()),
            device: None,
        }
    }

    fn assert_invalid_code(result: Result<ConfirmCompanyPurgeResponse, UseCaseError>) {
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

    fn assert_too_many_attempts(result: Result<ConfirmCompanyPurgeResponse, UseCaseError>) {
        match result {
            Err(UseCaseError::RateLimited { code, message }) => {
                assert_eq!(code, "too_many_attempts");
                assert_eq!(message, "Muitas tentativas. Tente de novo mais tarde.");
            }
            Err(other) => panic!("expected too_many_attempts, got {other:?}"),
            Ok(_) => panic!("expected too_many_attempts, got a confirmation"),
        }
    }

    fn confirmed_events(setup: &Setup) -> Vec<CompanyPurgeConfirmed> {
        setup
            .codes
            .events()
            .iter()
            .filter(|event| event.event_type == "CompanyPurgeConfirmed")
            .map(|event| event.decode().unwrap())
            .collect()
    }

    fn protected(
        code: &LoginCode,
        tries: Vec<LoginActivity>,
    ) -> (Setup, Arc<FakeLoginActivityRepository>) {
        let activity = Arc::new(FakeLoginActivityRepository::with(tries, vec![]));
        let codes =
            FakeLoginCodeRepository::with(vec![code.clone()]).protected_by(activity.clone());
        let codes = Arc::new(codes);
        let usecase = ConfirmCompanyPurgeUseCase::new(codes.clone(), code_secret())
            .protected_by(lockout_protection(&activity, &Arc::default()));
        (Setup { codes, usecase }, activity)
    }

    #[tokio::test(start_paused = true)]
    async fn from_the_sixth_wrong_try_on_a_refusal_waits_and_the_right_code_never_does() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = purge_code(user_id, purge_request_id, "123456");
        let (setup, activity) = protected(&code, confirmations_of(user_id, 4));
        setup.codes.add_failed_tries(user_id, 20, Utc::now());
        let caller = user_caller(user_id);

        for (wrong, seconds) in [("000000", 0), ("111111", 2), ("222222", 4)] {
            let started = Instant::now();
            let refused = setup
                .usecase
                .handle(&caller, confirmation(purge_request_id, wrong))
                .await;

            assert_invalid_code(refused);
            assert_eq!(started.elapsed().as_secs(), seconds, "{wrong}");
        }
        let started = Instant::now();
        let confirmed = setup
            .usecase
            .handle(&caller, confirmation(purge_request_id, "123456"))
            .await;

        assert!(confirmed.is_ok());
        assert!(started.elapsed().is_zero());
        assert_eq!(activity.all().len(), 7);
    }

    #[tokio::test(start_paused = true)]
    async fn a_locked_address_gets_too_many_attempts_at_once_with_or_without_a_code_to_check() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = purge_code(user_id, purge_request_id, "123456");
        let (setup, activity) = protected(&code, tries_from(OFFICE, 30));
        let started = Instant::now();

        for request in [purge_request_id, Uuid::now_v7()] {
            let refused = setup
                .usecase
                .handle(&user_caller(user_id), confirmation(request, "123456"))
                .await;

            assert_too_many_attempts(refused);
        }

        assert!(started.elapsed().is_zero());
        assert_eq!(setup.codes.stored(code.id()).unwrap().attempts(), 0);
        assert_eq!(activity.all().len(), 30);
    }

    #[tokio::test]
    async fn the_right_code_uses_it_and_publishes_company_purge_confirmed() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = purge_code(user_id, purge_request_id, "123456");
        let setup = setup(vec![code.clone()]);

        let confirmed = setup
            .usecase
            .handle(
                &user_caller(user_id),
                confirmation(purge_request_id, "123456"),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(confirmed.id(), code.id());
        let stored = setup.codes.stored(code.id()).unwrap();
        assert!(stored.used_at().is_some());
        assert_eq!(stored.attempts(), 1);
        assert_eq!(
            confirmed_events(&setup),
            [CompanyPurgeConfirmed {
                purge_request_id,
                user_id,
            }]
        );
    }

    #[tokio::test]
    async fn audits_the_attempt_and_the_confirmation_without_the_code() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = purge_code(user_id, purge_request_id, "123456");
        let setup = setup(vec![code.clone()]);

        setup
            .usecase
            .handle(
                &user_caller(user_id),
                confirmation(purge_request_id, "123456"),
            )
            .await
            .unwrap();

        let actions = setup.codes.actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].action, "auth.login_code.attempt");
        let action = &actions[1];
        assert_eq!(action.action, "auth.login_code.confirm_company_purge");
        assert_eq!(action.entity, "login_code");
        assert_eq!(action.entity_id, code.id());
        assert_eq!(action.personal_fields, ["/destination"]);
        assert_eq!(action.subject_ids, [user_id]);
        assert_eq!(action.company_id, None);
        let after = action.after.as_ref().unwrap();
        assert_eq!(
            after["purge_request_id"],
            serde_json::json!(purge_request_id)
        );
        assert!(!after["used_at"].is_null());
        for action in &actions {
            let text = serde_json::to_string(action).unwrap();
            assert!(!text.contains("123456"));
            assert!(!text.contains(code.code_hash()));
        }
    }

    #[tokio::test]
    async fn a_wrong_code_is_invalid_code_counts_an_attempt_and_publishes_nothing() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = purge_code(user_id, purge_request_id, "123456");
        let setup = setup(vec![code.clone()]);

        assert_invalid_code(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    confirmation(purge_request_id, "654321"),
                )
                .await,
        );

        let stored = setup.codes.stored(code.id()).unwrap();
        assert_eq!(stored.attempts(), 1);
        assert_eq!(stored.used_at(), None);
        assert!(confirmed_events(&setup).is_empty());
        assert_eq!(setup.codes.actions().len(), 1);
        assert_eq!(setup.codes.actions()[0].action, "auth.login_code.attempt");
    }

    #[tokio::test]
    async fn an_expired_code_is_invalid_code_and_counts_no_attempt() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = created_minutes_ago(&purge_code(user_id, purge_request_id, "123456"), 11);
        let setup = setup(vec![code.clone()]);

        assert_invalid_code(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    confirmation(purge_request_id, "123456"),
                )
                .await,
        );

        assert_eq!(setup.codes.stored(code.id()).unwrap().attempts(), 0);
        assert!(confirmed_events(&setup).is_empty());
        assert!(setup.codes.actions().is_empty());
    }

    #[tokio::test]
    async fn after_five_wrong_attempts_even_the_right_code_stops_working() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = purge_code(user_id, purge_request_id, "123456");
        let setup = setup(vec![code.clone()]);
        let caller = user_caller(user_id);

        for _ in 0..5 {
            assert_invalid_code(
                setup
                    .usecase
                    .handle(&caller, confirmation(purge_request_id, "000000"))
                    .await,
            );
        }

        assert_invalid_code(
            setup
                .usecase
                .handle(&caller, confirmation(purge_request_id, "123456"))
                .await,
        );
        assert_eq!(setup.codes.stored(code.id()).unwrap().attempts(), 5);
        assert!(confirmed_events(&setup).is_empty());
    }

    #[tokio::test]
    async fn the_right_code_on_the_fifth_try_is_accepted() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let setup = setup(vec![purge_code(user_id, purge_request_id, "123456")]);
        let caller = user_caller(user_id);
        for _ in 0..4 {
            assert_invalid_code(
                setup
                    .usecase
                    .handle(&caller, confirmation(purge_request_id, "000000"))
                    .await,
            );
        }

        setup
            .usecase
            .handle(&caller, confirmation(purge_request_id, "123456"))
            .await
            .unwrap();

        assert_eq!(confirmed_events(&setup).len(), 1);
    }

    #[tokio::test]
    async fn the_21st_wrong_try_in_24_hours_gets_too_many_attempts_even_with_the_right_code() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = purge_code(user_id, purge_request_id, "123456");
        let setup = setup(vec![code.clone()]);
        setup
            .codes
            .add_failed_tries(user_id, 20, Utc::now() - TimeDelta::hours(23));

        assert_too_many_attempts(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    confirmation(purge_request_id, "123456"),
                )
                .await,
        );

        let stored = setup.codes.stored(code.id()).unwrap();
        assert_eq!((stored.attempts(), stored.used_at()), (0, None));
        assert!(confirmed_events(&setup).is_empty());
        assert!(setup.codes.actions().is_empty());
    }

    #[tokio::test]
    async fn a_capped_user_without_a_code_gets_too_many_attempts() {
        let user_id = Uuid::now_v7();
        let setup = setup(vec![]);
        setup
            .codes
            .add_failed_tries(user_id, 20, Utc::now() - TimeDelta::hours(1));

        assert_too_many_attempts(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    confirmation(Uuid::now_v7(), "123456"),
                )
                .await,
        );
    }

    #[tokio::test]
    async fn the_cap_lifts_once_the_wrong_tries_are_older_than_24_hours() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let setup = setup(vec![purge_code(user_id, purge_request_id, "123456")]);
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
                    confirmation(purge_request_id, "123456"),
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_user_at_the_send_cap_without_a_code_gets_too_many_attempts() {
        let user_id = Uuid::now_v7();
        let setup = setup(
            (1..=20)
                .map(|hours| sent_hours_ago(user_id, hours))
                .collect(),
        );

        assert_too_many_attempts(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    confirmation(Uuid::now_v7(), "123456"),
                )
                .await,
        );
    }

    #[tokio::test]
    async fn the_send_cap_does_not_block_a_code_sent_before_it() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut codes: Vec<LoginCode> = (1..=19)
            .map(|hours| sent_hours_ago(user_id, hours))
            .collect();
        codes.push(purge_code(user_id, purge_request_id, "123456"));
        let setup = setup(codes);

        assert!(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    confirmation(purge_request_id, "123456"),
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn confirming_forgets_every_try_of_that_code_and_keeps_the_others() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = purge_code(user_id, purge_request_id, "123456");
        let setup = setup(vec![code.clone()]);
        let caller = user_caller(user_id);
        setup
            .codes
            .add_failed_tries(user_id, 1, Utc::now() - TimeDelta::hours(1));
        for _ in 0..2 {
            assert_invalid_code(
                setup
                    .usecase
                    .handle(&caller, confirmation(purge_request_id, "000000"))
                    .await,
            );
        }

        setup
            .usecase
            .handle(&caller, confirmation(purge_request_id, "123456"))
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
    async fn a_request_with_no_code_counts_no_try_towards_the_cap() {
        let user_id = Uuid::now_v7();
        let setup = setup(vec![purge_code(user_id, Uuid::now_v7(), "123456")]);

        assert_invalid_code(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    confirmation(Uuid::now_v7(), "123456"),
                )
                .await,
        );

        assert!(setup.codes.tries().is_empty());
    }

    #[tokio::test]
    async fn wrong_tries_on_the_codes_of_four_requests_add_up_to_one_cap_of_the_user() {
        let user_id = Uuid::now_v7();
        let spent: Vec<Uuid> = (0..4).map(|_| Uuid::now_v7()).collect();
        let fresh = Uuid::now_v7();
        let mut codes: Vec<LoginCode> = spent
            .iter()
            .map(|request| purge_code(user_id, *request, "123456"))
            .collect();
        codes.push(purge_code(user_id, fresh, "123456"));
        let setup = setup(codes);
        let caller = user_caller(user_id);
        for request in &spent {
            for _ in 0..5 {
                assert_invalid_code(
                    setup
                        .usecase
                        .handle(&caller, confirmation(*request, "000000"))
                        .await,
                );
            }
        }

        let result = setup
            .usecase
            .handle(&caller, confirmation(fresh, "123456"))
            .await;

        assert_eq!(setup.codes.tries().len(), 20);
        assert_too_many_attempts(result);
        let untouched = setup
            .codes
            .all()
            .into_iter()
            .find(|code| code.purge_request_id() == Some(fresh))
            .unwrap();
        assert_eq!((untouched.attempts(), untouched.used_at()), (0, None));
    }

    #[tokio::test]
    async fn a_code_works_only_once() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let setup = setup(vec![purge_code(user_id, purge_request_id, "123456")]);
        let caller = user_caller(user_id);
        setup
            .usecase
            .handle(&caller, confirmation(purge_request_id, "123456"))
            .await
            .unwrap();

        assert_invalid_code(
            setup
                .usecase
                .handle(&caller, confirmation(purge_request_id, "123456"))
                .await,
        );
        assert_eq!(confirmed_events(&setup).len(), 1);
    }

    #[tokio::test]
    async fn the_code_of_another_request_is_invalid_code_and_counts_no_attempt() {
        let user_id = Uuid::now_v7();
        let code = purge_code(user_id, Uuid::now_v7(), "123456");
        let setup = setup(vec![code.clone()]);

        assert_invalid_code(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    confirmation(Uuid::now_v7(), "123456"),
                )
                .await,
        );

        let stored = setup.codes.stored(code.id()).unwrap();
        assert_eq!(stored.attempts(), 0);
        assert_eq!(stored.used_at(), None);
        assert!(confirmed_events(&setup).is_empty());
    }

    #[tokio::test]
    async fn purges_of_two_requests_are_confirmed_independently() {
        let user_id = Uuid::now_v7();
        let (first_request, second_request) = (Uuid::now_v7(), Uuid::now_v7());
        let first = created_minutes_ago(&purge_code(user_id, first_request, "111111"), 2);
        let second = purge_code(user_id, second_request, "222222");
        let setup = setup(vec![first, second]);
        let caller = user_caller(user_id);

        for (purge_request_id, code) in [(first_request, "111111"), (second_request, "222222")] {
            setup
                .usecase
                .handle(&caller, confirmation(purge_request_id, code))
                .await
                .unwrap();
        }

        assert_eq!(
            confirmed_events(&setup),
            [
                CompanyPurgeConfirmed {
                    purge_request_id: first_request,
                    user_id,
                },
                CompanyPurgeConfirmed {
                    purge_request_id: second_request,
                    user_id,
                },
            ]
        );
    }

    #[tokio::test]
    async fn only_the_newest_code_of_a_purge_request_can_be_confirmed() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let older = created_minutes_ago(&purge_code(user_id, purge_request_id, "111111"), 2);
        let newer = purge_code(user_id, purge_request_id, "222222");
        let setup = setup(vec![older.clone(), newer.clone()]);
        let caller = user_caller(user_id);

        assert_invalid_code(
            setup
                .usecase
                .handle(&caller, confirmation(purge_request_id, "111111"))
                .await,
        );
        setup
            .usecase
            .handle(&caller, confirmation(purge_request_id, "222222"))
            .await
            .unwrap();

        assert_eq!(setup.codes.stored(older.id()).unwrap().used_at(), None);
        assert!(setup.codes.stored(newer.id()).unwrap().used_at().is_some());
        assert_eq!(confirmed_events(&setup).len(), 1);
    }

    #[tokio::test]
    async fn an_older_code_of_the_request_is_not_revived_when_the_newest_one_was_used() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let older = created_minutes_ago(&purge_code(user_id, purge_request_id, "111111"), 2);
        let newer = purge_code(user_id, purge_request_id, "222222");
        let setup = setup(vec![older, newer]);
        let caller = user_caller(user_id);
        setup
            .usecase
            .handle(&caller, confirmation(purge_request_id, "222222"))
            .await
            .unwrap();

        assert_invalid_code(
            setup
                .usecase
                .handle(&caller, confirmation(purge_request_id, "111111"))
                .await,
        );
        assert_eq!(confirmed_events(&setup).len(), 1);
    }

    #[tokio::test]
    async fn the_code_of_another_user_is_invalid_code() {
        let purge_request_id = Uuid::now_v7();
        let code = purge_code(Uuid::now_v7(), purge_request_id, "123456");
        let setup = setup(vec![code.clone()]);

        assert_invalid_code(
            setup
                .usecase
                .handle(
                    &user_caller(Uuid::now_v7()),
                    confirmation(purge_request_id, "123456"),
                )
                .await,
        );
        assert_eq!(setup.codes.stored(code.id()).unwrap().attempts(), 0);
        assert!(confirmed_events(&setup).is_empty());
    }

    #[tokio::test]
    async fn a_login_sign_up_or_contact_change_code_never_confirms_a_purge() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let setup = setup(vec![
            code_of(user_id, LoginCodePurpose::Login, None, "111111"),
            code_of(user_id, LoginCodePurpose::SignUp, None, "222222"),
            code_of(user_id, LoginCodePurpose::ContactChange, None, "333333"),
        ]);

        for code in ["111111", "222222", "333333"] {
            assert_invalid_code(
                setup
                    .usecase
                    .handle(&user_caller(user_id), confirmation(purge_request_id, code))
                    .await,
            );
        }
        assert!(confirmed_events(&setup).is_empty());
        assert!(setup.codes.actions().is_empty());
    }

    #[tokio::test]
    async fn a_newer_login_code_does_not_replace_the_company_purge_code() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let purge = created_minutes_ago(&purge_code(user_id, purge_request_id, "123456"), 1);
        let login = code_of(user_id, LoginCodePurpose::Login, None, "654321");
        let setup = setup(vec![purge.clone(), login.clone()]);

        setup
            .usecase
            .handle(
                &user_caller(user_id),
                confirmation(purge_request_id, "123456"),
            )
            .await
            .unwrap();

        assert!(setup.codes.stored(purge.id()).unwrap().used_at().is_some());
        assert_eq!(setup.codes.stored(login.id()).unwrap().used_at(), None);
    }

    #[tokio::test]
    async fn only_a_logged_in_user_confirms_a_company_purge() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let setup = setup(vec![purge_code(user_id, purge_request_id, "123456")]);

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &Caller::new(None, CallerKind::Anonymous),
                    confirmation(purge_request_id, "123456"),
                )
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
        for kind in [CallerKind::Integration(Uuid::now_v7()), CallerKind::System] {
            assert!(matches!(
                setup
                    .usecase
                    .handle(
                        &Caller::new(None, kind),
                        confirmation(purge_request_id, "123456"),
                    )
                    .await,
                Err(UseCaseError::Forbidden("user"))
            ));
        }
        assert!(setup.codes.actions().is_empty());
        assert!(confirmed_events(&setup).is_empty());
    }

    struct YieldsBetweenReadAndWrite {
        inner: Arc<FakeLoginCodeRepository>,
        read_as: Option<LoginCode>,
    }

    #[async_trait]
    impl LoginCodeRepository for YieldsBetweenReadAndWrite {
        async fn latest(
            &self,
            user_id: Uuid,
            purposes: &[LoginCodePurpose],
        ) -> Result<Vec<LoginCode>, RepositoryError> {
            self.inner.latest(user_id, purposes).await
        }

        async fn latest_of_purge_request(
            &self,
            user_id: Uuid,
            purge_request_id: Uuid,
        ) -> Result<Option<LoginCode>, RepositoryError> {
            let code = match &self.read_as {
                Some(stale) => Ok(Some(stale.clone())),
                None => {
                    self.inner
                        .latest_of_purge_request(user_id, purge_request_id)
                        .await
                }
            };
            tokio::task::yield_now().await;
            code
        }

        async fn issue(
            &self,
            code: &LoginCode,
            limits: &[SendLimit],
            action: &ActionPerformed,
            events: &[EventEnvelope],
            inbox: Option<&InboxEntry>,
        ) -> Result<Issue, RepositoryError> {
            self.inner.issue(code, limits, action, events, inbox).await
        }

        async fn record_attempt(
            &self,
            code: &LoginCode,
            action: &ActionPerformed,
        ) -> Result<Attempt, RepositoryError> {
            let counted = self.inner.record_attempt(code, action).await;
            tokio::task::yield_now().await;
            counted
        }

        async fn capped(
            &self,
            user_id: Uuid,
            limits: &[SendLimit],
        ) -> Result<bool, RepositoryError> {
            self.inner.capped(user_id, limits).await
        }

        async fn confirm(
            &self,
            used_code: &LoginCode,
            action: &ActionPerformed,
            events: &[EventEnvelope],
        ) -> Result<bool, RepositoryError> {
            self.inner.confirm(used_code, action, events).await
        }
    }

    async fn at_once(
        codes: &Arc<FakeLoginCodeRepository>,
        user_id: Uuid,
        purge_request_id: Uuid,
        tries: &[&str],
    ) -> Vec<Result<ConfirmCompanyPurgeResponse, UseCaseError>> {
        let usecase = Arc::new(ConfirmCompanyPurgeUseCase::new(
            Arc::new(YieldsBetweenReadAndWrite {
                inner: codes.clone(),
                read_as: None,
            }),
            code_secret(),
        ));
        let tasks: Vec<_> = tries
            .iter()
            .map(|code| {
                let usecase = usecase.clone();
                let caller = user_caller(user_id);
                let request = confirmation(purge_request_id, code);
                tokio::spawn(async move { usecase.handle(&caller, request).await })
            })
            .collect();
        let mut results = Vec::new();
        for task in tasks {
            results.push(task.await.unwrap());
        }
        results
    }

    #[tokio::test]
    async fn two_confirmations_at_once_use_the_code_and_publish_one_event() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = purge_code(user_id, purge_request_id, "123456");
        let codes = Arc::new(FakeLoginCodeRepository::with(vec![code.clone()]));

        let results = at_once(&codes, user_id, purge_request_id, &["123456", "123456"]).await;

        let (confirmed, refused): (Vec<_>, Vec<_>) =
            results.into_iter().partition(|result| result.is_ok());
        assert_eq!(confirmed.len(), 1);
        assert_eq!(refused.len(), 1);
        for result in refused {
            assert_invalid_code(result);
        }
        let published = codes
            .events()
            .into_iter()
            .filter(|event| event.event_type == "CompanyPurgeConfirmed")
            .count();
        assert_eq!(published, 1);
        let stored = codes.stored(code.id()).unwrap();
        assert!(stored.used_at().is_some());
        assert_eq!(stored.attempts(), 2);
        let confirmations = codes
            .actions()
            .iter()
            .filter(|action| action.action == "auth.login_code.confirm_company_purge")
            .count();
        assert_eq!(confirmations, 1);
    }

    #[tokio::test]
    async fn parallel_wrong_tries_are_counted_five_at_most() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = purge_code(user_id, purge_request_id, "123456");
        let codes = Arc::new(FakeLoginCodeRepository::with(vec![code.clone()]));

        let results = at_once(
            &codes,
            user_id,
            purge_request_id,
            &[
                "000001", "000002", "000003", "000004", "000005", "000006", "000007", "000008",
            ],
        )
        .await;

        assert_eq!(results.len(), 8);
        for result in results {
            assert_invalid_code(result);
        }
        let stored = codes.stored(code.id()).unwrap();
        assert_eq!(stored.attempts(), 5);
        assert_eq!(stored.used_at(), None);
        let attempts = codes
            .actions()
            .iter()
            .filter(|action| action.action == "auth.login_code.attempt")
            .count();
        assert_eq!(attempts, 5);
        assert!(
            codes
                .events()
                .iter()
                .all(|event| event.event_type != "CompanyPurgeConfirmed")
        );
    }

    #[tokio::test]
    async fn parallel_right_submissions_use_the_code_once_and_leave_no_try() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = purge_code(user_id, purge_request_id, "123456");
        let codes = Arc::new(FakeLoginCodeRepository::with(vec![code.clone()]));

        let results = at_once(
            &codes,
            user_id,
            purge_request_id,
            &["123456", "123456", "123456", "123456"],
        )
        .await;

        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert!(codes.stored(code.id()).unwrap().used_at().is_some());
        assert!(codes.tries().is_empty());
    }

    #[tokio::test]
    async fn parallel_tries_never_take_the_user_past_the_cap() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = purge_code(user_id, purge_request_id, "123456");
        let codes = Arc::new(FakeLoginCodeRepository::with(vec![code.clone()]));
        codes.add_failed_tries(user_id, 18, Utc::now() - TimeDelta::hours(1));

        let results = at_once(
            &codes,
            user_id,
            purge_request_id,
            &["000001", "000002", "000003", "000004", "000005"],
        )
        .await;

        let mut capped = 0;
        for result in results {
            match result {
                Err(UseCaseError::RateLimited {
                    code: "too_many_attempts",
                    ..
                }) => capped += 1,
                other => assert_invalid_code(other),
            }
        }
        assert_eq!(capped, 3);
        assert_eq!(codes.tries().len(), 20);
        assert_eq!(codes.stored(code.id()).unwrap().attempts(), 2);
    }

    #[tokio::test]
    async fn a_try_the_repository_refuses_to_count_is_never_compared_even_with_the_right_code() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let fresh = purge_code(user_id, purge_request_id, "123456");
        let exhausted = LoginCode::restore(LoginCodeRecord {
            id: fresh.id(),
            user_id,
            purpose: fresh.purpose(),
            purge_request_id: fresh.purge_request_id(),
            channel: fresh.channel(),
            destination: fresh.destination().to_string(),
            code_hash: fresh.code_hash().to_string(),
            attempts: 5,
            expires_at: fresh.expires_at(),
            used_at: None,
            created_at: fresh.created_at(),
        })
        .unwrap();
        let codes = Arc::new(FakeLoginCodeRepository::with(vec![exhausted]));
        let usecase = ConfirmCompanyPurgeUseCase::new(
            Arc::new(YieldsBetweenReadAndWrite {
                inner: codes.clone(),
                read_as: Some(fresh.clone()),
            }),
            code_secret(),
        );

        assert_invalid_code(
            usecase
                .handle(
                    &user_caller(user_id),
                    confirmation(purge_request_id, "123456"),
                )
                .await,
        );

        let stored = codes.stored(fresh.id()).unwrap();
        assert_eq!((stored.attempts(), stored.used_at()), (5, None));
        assert!(codes.events().is_empty());
        assert!(codes.actions().is_empty());
    }

    #[tokio::test]
    async fn the_audit_of_a_wrong_attempt_carries_neither_the_guess_nor_the_hash() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = purge_code(user_id, purge_request_id, "123456");
        let setup = setup(vec![code.clone()]);

        assert_invalid_code(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    confirmation(purge_request_id, "654321"),
                )
                .await,
        );

        let actions = setup.codes.actions();
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        assert_eq!(action.action, "auth.login_code.attempt");
        assert_eq!(action.entity_id, code.id());
        assert_eq!(action.personal_fields, ["/destination"]);
        assert_eq!(action.subject_ids, [user_id]);
        let text = serde_json::to_string(action).unwrap();
        assert!(!text.contains("654321"));
        assert!(!text.contains("123456"));
        assert!(!text.contains(code.code_hash()));
    }

    #[tokio::test]
    async fn a_malformed_code_counts_an_attempt_and_is_invalid_code() {
        let (user_id, purge_request_id) = (Uuid::now_v7(), Uuid::now_v7());
        let code = purge_code(user_id, purge_request_id, "123456");
        let setup = setup(vec![code.clone()]);

        for malformed in ["", "12345", "1234567", "abcdef"] {
            assert_invalid_code(
                setup
                    .usecase
                    .handle(
                        &user_caller(user_id),
                        confirmation(purge_request_id, malformed),
                    )
                    .await,
            );
        }

        let stored = setup.codes.stored(code.id()).unwrap();
        assert_eq!(stored.attempts(), 4);
        assert_eq!(stored.used_at(), None);
        assert!(confirmed_events(&setup).is_empty());
    }

    #[tokio::test]
    async fn the_code_of_a_request_cannot_confirm_another_request_of_the_same_user() {
        let user_id = Uuid::now_v7();
        let (first_request, second_request) = (Uuid::now_v7(), Uuid::now_v7());
        let first = purge_code(user_id, first_request, "111111");
        let second = purge_code(user_id, second_request, "222222");
        let setup = setup(vec![first.clone(), second.clone()]);

        assert_invalid_code(
            setup
                .usecase
                .handle(
                    &user_caller(user_id),
                    confirmation(second_request, "111111"),
                )
                .await,
        );

        assert_eq!(setup.codes.stored(first.id()).unwrap().used_at(), None);
        assert_eq!(setup.codes.stored(second.id()).unwrap().used_at(), None);
        assert_eq!(setup.codes.stored(second.id()).unwrap().attempts(), 1);
        assert!(confirmed_events(&setup).is_empty());
    }
}
