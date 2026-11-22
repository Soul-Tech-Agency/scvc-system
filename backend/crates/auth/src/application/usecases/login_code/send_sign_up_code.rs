use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::{Channel, LoginCodePurpose};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::{CodeOrder, issue_code};
use crate::application::config::AuthConfig;
use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
use crate::application::usecases::require_system;

pub struct SendSignUpCodeRequest {
    pub user_id: Uuid,
    pub channel: Channel,
    pub email: String,
    pub phone: String,
    pub inbox: InboxEntry,
}

pub struct SendSignUpCodeResponse {
    pub sent: bool,
}

pub struct SendSignUpCodeUseCase {
    login_code_repository: Arc<dyn LoginCodeRepository>,
    config: AuthConfig,
}

impl SendSignUpCodeUseCase {
    pub fn new(login_code_repository: Arc<dyn LoginCodeRepository>, config: AuthConfig) -> Self {
        Self {
            login_code_repository,
            config,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: SendSignUpCodeRequest,
    ) -> Result<SendSignUpCodeResponse, UseCaseError> {
        require_system(caller)?;

        let destination = match request.channel {
            Channel::Email => &request.email,
            Channel::WhatsApp => &request.phone,
        };
        let sent = issue_code(
            self.login_code_repository.as_ref(),
            &self.config,
            caller,
            CodeOrder {
                user_id: request.user_id,
                purpose: LoginCodePurpose::SignUp,
                purge_request_id: None,
                channel: request.channel,
                destination,
                inbox: Some(&request.inbox),
            },
        )
        .await?;

        Ok(SendSignUpCodeResponse { sent })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::usecases::login_code::test_support::{config, sent_codes};

    fn setup() -> (Arc<FakeLoginCodeRepository>, SendSignUpCodeUseCase) {
        let codes = Arc::new(FakeLoginCodeRepository::default());
        let usecase = SendSignUpCodeUseCase::new(codes.clone(), config());
        (codes, usecase)
    }

    fn request(user_id: Uuid, channel: Channel, event_id: Uuid) -> SendSignUpCodeRequest {
        SendSignUpCodeRequest {
            user_id,
            channel,
            email: "ana@example.com".into(),
            phone: "+5514999999999".into(),
            inbox: InboxEntry {
                event_id,
                subscriber: "auth.UserRegistered",
            },
        }
    }

    #[tokio::test]
    async fn sends_a_sign_up_code_by_email() {
        let (codes, usecase) = setup();
        let user_id = Uuid::now_v7();

        let response = usecase
            .handle(
                &Caller::system(None),
                request(user_id, Channel::Email, Uuid::now_v7()),
            )
            .await
            .unwrap();

        assert!(response.sent);
        let sent = sent_codes(&codes.events.lock().unwrap());
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].user_id, user_id);
        assert_eq!(sent[0].purpose, LoginCodePurpose::SignUp);
        assert_eq!(sent[0].destination, "ana@example.com");
    }

    #[tokio::test]
    async fn sends_by_whatsapp_to_the_phone() {
        let (codes, usecase) = setup();

        usecase
            .handle(
                &Caller::system(None),
                request(Uuid::now_v7(), Channel::WhatsApp, Uuid::now_v7()),
            )
            .await
            .unwrap();

        let sent = sent_codes(&codes.events.lock().unwrap());
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(sent[0].destination, "+5514999999999");
    }

    #[tokio::test]
    async fn ignores_an_event_already_processed() {
        let (codes, usecase) = setup();
        let user_id = Uuid::now_v7();
        let event_id = Uuid::now_v7();

        usecase
            .handle(
                &Caller::system(None),
                request(user_id, Channel::Email, event_id),
            )
            .await
            .unwrap();
        codes.codes.lock().unwrap().clear();
        let response = usecase
            .handle(
                &Caller::system(None),
                request(user_id, Channel::Email, event_id),
            )
            .await
            .unwrap();

        assert!(!response.sent);
        assert!(codes.all().is_empty());
    }

    #[tokio::test]
    async fn records_only_the_inbox_above_the_limit() {
        let (codes, usecase) = setup();
        let user_id = Uuid::now_v7();

        usecase
            .handle(
                &Caller::system(None),
                request(user_id, Channel::Email, Uuid::now_v7()),
            )
            .await
            .unwrap();
        let event_id = Uuid::now_v7();
        let response = usecase
            .handle(
                &Caller::system(None),
                request(user_id, Channel::Email, event_id),
            )
            .await
            .unwrap();

        assert!(!response.sent);
        assert_eq!(codes.all().len(), 1);
        assert!(
            codes
                .inbox
                .lock()
                .unwrap()
                .contains(&(event_id, "auth.UserRegistered"))
        );
    }

    #[tokio::test]
    async fn rejects_a_caller_that_is_not_the_system() {
        let (_, usecase) = setup();
        let caller = Caller::new(None, CallerKind::User(Uuid::now_v7()));

        assert!(matches!(
            usecase
                .handle(
                    &caller,
                    request(Uuid::now_v7(), Channel::Email, Uuid::now_v7())
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
