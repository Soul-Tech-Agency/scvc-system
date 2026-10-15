use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, CompanyPurgeConfirmed, EventEnvelope};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, login_code_json};
use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
use crate::enterprise::entities::login_code::{LoginCode, invalid_code};
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;

pub struct ConfirmCompanyPurgeRequest {
    pub purge_request_id: Uuid,
    pub code: String,
}

pub struct ConfirmCompanyPurgeResponse {
    pub data: LoginCode,
}

pub struct ConfirmCompanyPurgeUseCase {
    login_code_repository: Arc<dyn LoginCodeRepository>,
    code_secret: CodeSecret,
}

impl ConfirmCompanyPurgeUseCase {
    pub fn new(
        login_code_repository: Arc<dyn LoginCodeRepository>,
        code_secret: CodeSecret,
    ) -> Self {
        Self {
            login_code_repository,
            code_secret,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: ConfirmCompanyPurgeRequest,
    ) -> Result<ConfirmCompanyPurgeResponse, UseCaseError> {
        let user_id = caller.require_user()?;
        let now = Utc::now();

        let mut code = self
            .login_code_repository
            .latest_of_purge_request(user_id, request.purge_request_id)
            .await?
            .filter(|code| code.is_usable(now))
            .ok_or_else(invalid_code)?;

        if !code.take_try(now) {
            return Err(invalid_code().into());
        }
        let attempt =
            ActionPerformed::new(caller, "auth.login_code.attempt", "login_code", code.id())
                .after(login_code_json(&code))
                .personal_fields(PERSONAL_FIELDS)
                .subject_ids([user_id]);
        if !self
            .login_code_repository
            .record_attempt(&code, &attempt)
            .await?
            || !code.confirm(&self.code_secret, &request.code, now)
        {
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
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::traits::login_code_repository::Issue;
    use crate::application::usecases::fixtures::{code_secret, user_caller};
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

    fn confirmed_events(setup: &Setup) -> Vec<CompanyPurgeConfirmed> {
        setup
            .codes
            .events()
            .iter()
            .filter(|event| event.event_type == "CompanyPurgeConfirmed")
            .map(|event| event.decode().unwrap())
            .collect()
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
        ) -> Result<bool, RepositoryError> {
            let counted = self.inner.record_attempt(code, action).await;
            tokio::task::yield_now().await;
            counted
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
