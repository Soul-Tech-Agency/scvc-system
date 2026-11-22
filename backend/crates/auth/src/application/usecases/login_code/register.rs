use std::sync::Arc;

use shared_kernel::value_objects::LoginCodePurpose;
use shared_kernel::{Caller, UseCaseError};

use super::{CodeOrder, issue_code};
use crate::application::config::AuthConfig;
use crate::application::ports::user_directory::{Contact, UserDirectory};
use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;

pub struct RegisterLoginCodeRequest {
    pub contact: String,
}

pub struct RegisterLoginCodeResponse;

pub struct RegisterLoginCodeUseCase {
    users: Arc<dyn UserDirectory>,
    login_code_repository: Arc<dyn LoginCodeRepository>,
    config: AuthConfig,
}

impl RegisterLoginCodeUseCase {
    pub fn new(
        users: Arc<dyn UserDirectory>,
        login_code_repository: Arc<dyn LoginCodeRepository>,
        config: AuthConfig,
    ) -> Self {
        Self {
            users,
            login_code_repository,
            config,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: RegisterLoginCodeRequest,
    ) -> Result<RegisterLoginCodeResponse, UseCaseError> {
        let contact = Contact::parse(&request.contact)?;
        let Some(user) = self.users.find_by_contact(&contact).await? else {
            return Ok(RegisterLoginCodeResponse);
        };
        let purpose = if user.confirmed {
            LoginCodePurpose::Login
        } else {
            LoginCodePurpose::SignUp
        };

        issue_code(
            self.login_code_repository.as_ref(),
            &self.config,
            caller,
            CodeOrder {
                user_id: user.id,
                purpose,
                purge_request_id: None,
                channel: contact.channel(),
                destination: contact.as_str(),
                inbox: None,
            },
        )
        .await?;

        Ok(RegisterLoginCodeResponse)
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};
    use shared_kernel::value_objects::Channel;
    use shared_kernel::{CallerKind, DomainError};
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::user_directory::FakeUserDirectory;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::secrets::hash_code;
    use crate::application::usecases::login_code::test_support::{config, sent_codes};
    use crate::enterprise::entities::login_code::LoginCode;

    struct Setup {
        users: Arc<FakeUserDirectory>,
        codes: Arc<FakeLoginCodeRepository>,
        usecase: RegisterLoginCodeUseCase,
    }

    fn setup() -> Setup {
        let users = Arc::new(FakeUserDirectory::default());
        let codes = Arc::new(FakeLoginCodeRepository::default());
        let usecase = RegisterLoginCodeUseCase::new(users.clone(), codes.clone(), config());
        Setup {
            users,
            codes,
            usecase,
        }
    }

    fn anonymous() -> Caller {
        Caller::new(Some(Uuid::now_v7()), CallerKind::Anonymous)
    }

    async fn request(
        setup: &Setup,
        contact: &str,
    ) -> Result<RegisterLoginCodeResponse, UseCaseError> {
        setup
            .usecase
            .handle(
                &anonymous(),
                RegisterLoginCodeRequest {
                    contact: contact.into(),
                },
            )
            .await
    }

    #[tokio::test]
    async fn sends_a_login_code_by_email_to_a_confirmed_user() {
        let setup = setup();
        let user = setup.users.add("ana@example.com", "+5514999999999", true);

        request(&setup, " Ana@Example.com ").await.unwrap();

        let sent = sent_codes(&setup.codes.events.lock().unwrap());
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].user_id, user.id);
        assert_eq!(sent[0].purpose, LoginCodePurpose::Login);
        assert_eq!(sent[0].channel, Channel::Email);
        assert_eq!(sent[0].destination, "ana@example.com");
        assert_eq!(sent[0].code.len(), 6);
        let stored = setup.codes.all();
        assert_eq!(
            stored[0].code_hash(),
            hash_code(config().code_secret(), &sent[0].code).unwrap()
        );
        assert_eq!(sent[0].expires_at, stored[0].expires_at());
    }

    #[tokio::test]
    async fn sends_by_whatsapp_when_the_user_typed_a_phone() {
        let setup = setup();
        setup.users.add("ana@example.com", "+5514999999999", true);

        request(&setup, "(14) 99999-9999").await.unwrap();

        let sent = sent_codes(&setup.codes.events.lock().unwrap());
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(sent[0].destination, "+5514999999999");
    }

    #[tokio::test]
    async fn sends_a_sign_up_code_to_an_unconfirmed_user() {
        let setup = setup();
        setup.users.add("ana@example.com", "+5514999999999", false);

        request(&setup, "ana@example.com").await.unwrap();

        let sent = sent_codes(&setup.codes.events.lock().unwrap());
        assert_eq!(sent[0].purpose, LoginCodePurpose::SignUp);
    }

    #[tokio::test]
    async fn answers_the_same_for_an_unknown_contact_and_sends_nothing() {
        let setup = setup();

        assert!(request(&setup, "ghost@example.com").await.is_ok());
        assert!(setup.codes.all().is_empty());
        assert!(setup.codes.events.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn rejects_a_malformed_contact() {
        let setup = setup();

        assert!(matches!(
            request(&setup, "not a contact").await,
            Err(UseCaseError::Domain(DomainError::Invalid { .. }))
        ));
    }

    #[tokio::test]
    async fn sends_nothing_a_second_time_within_a_minute() {
        let setup = setup();
        setup.users.add("ana@example.com", "+5514999999999", true);

        request(&setup, "ana@example.com").await.unwrap();
        assert!(request(&setup, "ana@example.com").await.is_ok());

        assert_eq!(setup.codes.all().len(), 1);
        assert_eq!(sent_codes(&setup.codes.events.lock().unwrap()).len(), 1);
    }

    #[tokio::test]
    async fn sends_nothing_above_five_codes_in_an_hour() {
        let setup = setup();
        let user = setup.users.add("ana@example.com", "+5514999999999", true);
        for minutes in [50, 40, 30, 20, 10] {
            setup.codes.insert(
                LoginCode::new(
                    user.id,
                    LoginCodePurpose::Login,
                    None,
                    Channel::Email,
                    "ana@example.com".into(),
                    "hash".into(),
                    Utc::now() - Duration::minutes(minutes),
                )
                .unwrap(),
            );
        }

        request(&setup, "ana@example.com").await.unwrap();

        assert_eq!(setup.codes.all().len(), 5);
    }

    #[tokio::test]
    async fn sends_again_when_the_last_code_is_older_than_a_minute() {
        let setup = setup();
        let user = setup.users.add("ana@example.com", "+5514999999999", true);
        setup.codes.insert(
            LoginCode::new(
                user.id,
                LoginCodePurpose::Login,
                None,
                Channel::Email,
                "ana@example.com".into(),
                "hash".into(),
                Utc::now() - Duration::minutes(2),
            )
            .unwrap(),
        );

        request(&setup, "ana@example.com").await.unwrap();

        assert_eq!(setup.codes.all().len(), 2);
    }

    #[tokio::test]
    async fn limits_per_destination_not_per_user() {
        let setup = setup();
        setup.users.add("ana@example.com", "+5514999999999", true);

        request(&setup, "ana@example.com").await.unwrap();
        request(&setup, "+5514999999999").await.unwrap();

        assert_eq!(setup.codes.all().len(), 2);
    }

    #[tokio::test]
    async fn records_an_action_without_the_code() {
        let setup = setup();
        let user = setup.users.add("ana@example.com", "+5514999999999", true);

        request(&setup, "ana@example.com").await.unwrap();

        let code = sent_codes(&setup.codes.events.lock().unwrap())[0]
            .code
            .clone();
        let actions = setup.codes.actions.lock().unwrap();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "auth.login_code.register");
        assert_eq!(actions[0].personal_fields, vec!["/destination".to_string()]);
        assert_eq!(actions[0].subject_ids, vec![user.id]);
        let text = serde_json::to_string(&actions[0]).unwrap();
        assert!(!text.contains(&code));
        assert!(!text.contains(setup.codes.all()[0].code_hash()));
    }
}
