use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::{Channel, LoginCodePurpose};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::{CodeOrder, issue_code};
use crate::application::config::AuthConfig;
use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
use crate::application::usecases::require_system;

pub struct SendUserPurgeCodeRequest {
    pub purge_request_id: Uuid,
    pub user_id: Uuid,
    pub channel: Channel,
    pub destination: String,
    pub inbox: InboxEntry,
}

pub struct SendUserPurgeCodeResponse {
    pub sent: bool,
}

pub struct SendUserPurgeCodeUseCase {
    login_code_repository: Arc<dyn LoginCodeRepository>,
    config: AuthConfig,
}

impl SendUserPurgeCodeUseCase {
    pub fn new(login_code_repository: Arc<dyn LoginCodeRepository>, config: AuthConfig) -> Self {
        Self {
            login_code_repository,
            config,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: SendUserPurgeCodeRequest,
    ) -> Result<SendUserPurgeCodeResponse, UseCaseError> {
        require_system(caller)?;

        let sent = issue_code(
            self.login_code_repository.as_ref(),
            &self.config,
            caller,
            CodeOrder {
                user_id: request.user_id,
                purpose: LoginCodePurpose::UserPurge,
                purge_request_id: Some(request.purge_request_id),
                channel: request.channel,
                destination: &request.destination,
                inbox: Some(&request.inbox),
            },
        )
        .await?;

        Ok(SendUserPurgeCodeResponse { sent })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::usecases::login_code::test_support::{config, sent_codes};

    fn setup() -> (Arc<FakeLoginCodeRepository>, SendUserPurgeCodeUseCase) {
        let codes = Arc::new(FakeLoginCodeRepository::default());
        let usecase = SendUserPurgeCodeUseCase::new(codes.clone(), config());
        (codes, usecase)
    }

    fn request(purge_request_id: Uuid, user_id: Uuid, event_id: Uuid) -> SendUserPurgeCodeRequest {
        SendUserPurgeCodeRequest {
            purge_request_id,
            user_id,
            channel: Channel::WhatsApp,
            destination: "+5514999999999".into(),
            inbox: InboxEntry {
                event_id,
                subscriber: "auth.UserPurgeRequested",
            },
        }
    }

    #[tokio::test]
    async fn sends_a_user_purge_code_for_the_request() {
        let (codes, usecase) = setup();
        let purge_request_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();

        let response = usecase
            .handle(
                &Caller::system(None),
                request(purge_request_id, user_id, Uuid::now_v7()),
            )
            .await
            .unwrap();

        assert!(response.sent);
        let stored = codes.all();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].purpose(), LoginCodePurpose::UserPurge);
        assert_eq!(stored[0].purge_request_id(), Some(purge_request_id));
        let sent = sent_codes(&codes.events.lock().unwrap());
        assert_eq!(sent[0].user_id, user_id);
        assert_eq!(sent[0].purpose, LoginCodePurpose::UserPurge);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(sent[0].destination, "+5514999999999");
    }

    #[tokio::test]
    async fn ignores_an_event_already_processed() {
        let (codes, usecase) = setup();
        let event_id = Uuid::now_v7();
        let order = || request(Uuid::now_v7(), Uuid::now_v7(), event_id);

        usecase
            .handle(&Caller::system(None), order())
            .await
            .unwrap();
        codes.codes.lock().unwrap().clear();
        let response = usecase
            .handle(&Caller::system(None), order())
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
                request(Uuid::now_v7(), user_id, Uuid::now_v7()),
            )
            .await
            .unwrap();
        let event_id = Uuid::now_v7();
        let response = usecase
            .handle(
                &Caller::system(None),
                request(Uuid::now_v7(), user_id, event_id),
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
                .contains(&(event_id, "auth.UserPurgeRequested"))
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
                    request(Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7())
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
