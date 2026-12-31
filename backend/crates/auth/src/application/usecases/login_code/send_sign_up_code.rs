use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::{Channel, LoginCodePurpose};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::{CodeOrder, IssuedCode, issue};
use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
use crate::application::usecases::require_system;
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;

pub struct SendSignUpCodeRequest {
    pub user_id: Uuid,
    pub channel: Channel,
    pub destination: String,
    pub inbox: InboxEntry,
}

pub struct SendSignUpCodeResponse {
    pub data: Option<IssuedCode>,
}

pub struct SendSignUpCodeUseCase {
    login_code_repository: Arc<dyn LoginCodeRepository>,
    code_secret: CodeSecret,
}

impl SendSignUpCodeUseCase {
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
        request: SendSignUpCodeRequest,
    ) -> Result<SendSignUpCodeResponse, UseCaseError> {
        require_system(caller)?;

        let data = issue(
            self.login_code_repository.as_ref(),
            &self.code_secret,
            caller,
            CodeOrder {
                action: "auth.login_code.send_sign_up_code",
                user_id: request.user_id,
                purpose: LoginCodePurpose::SignUp,
                purge_request_id: None,
                channel: request.channel,
                destination: &request.destination,
                requested_at: None,
                inbox: Some(&request.inbox),
            },
        )
        .await?;

        Ok(SendSignUpCodeResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use shared_kernel::events::LoginCodeRequested;

    use super::*;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::usecases::fixtures::{
        code_secret, codes_sent_by_email, sent_hours_ago,
    };

    fn request(user_id: Uuid, channel: Channel, destination: &str) -> SendSignUpCodeRequest {
        SendSignUpCodeRequest {
            user_id,
            channel,
            destination: destination.to_string(),
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "auth.UserRegistered",
            },
        }
    }

    fn usecase(repository: &Arc<FakeLoginCodeRepository>) -> SendSignUpCodeUseCase {
        SendSignUpCodeUseCase::new(repository.clone(), code_secret())
    }

    #[tokio::test]
    async fn sends_a_sign_up_code_through_the_chosen_channel() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let user_id = Uuid::now_v7();
        let request = request(user_id, Channel::WhatsApp, "+5514999999999");
        let inbox = request.inbox;

        let issued = usecase(&repository)
            .handle(&Caller::system(None), request)
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(issued.login_code.purpose(), LoginCodePurpose::SignUp);
        assert_eq!(issued.login_code.channel(), Channel::WhatsApp);
        assert_eq!(issued.login_code.destination(), "+5514999999999");
        assert!(repository.inbox_contains(&inbox));
        let event: LoginCodeRequested = repository.events()[0].decode().unwrap();
        assert_eq!(event.user_id, user_id);
        assert_eq!(event.code, issued.code.as_str());
        assert_eq!(
            repository.actions()[0].action,
            "auth.login_code.send_sign_up_code"
        );
    }

    #[tokio::test]
    async fn an_event_delivered_twice_sends_one_code() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let first = request(Uuid::now_v7(), Channel::Email, "ana@example.com");
        let again = SendSignUpCodeRequest {
            user_id: first.user_id,
            channel: first.channel,
            destination: first.destination.clone(),
            inbox: first.inbox,
        };
        usecase(&repository)
            .handle(&Caller::system(None), first)
            .await
            .unwrap();

        let response = usecase(&repository)
            .handle(&Caller::system(None), again)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 1);
    }

    #[tokio::test]
    async fn above_the_limit_records_only_the_inbox_entry() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        usecase(&repository)
            .handle(
                &Caller::system(None),
                request(Uuid::now_v7(), Channel::Email, "ana@example.com"),
            )
            .await
            .unwrap();
        let limited = request(Uuid::now_v7(), Channel::Email, "ana@example.com");
        let inbox = limited.inbox;

        let response = usecase(&repository)
            .handle(&Caller::system(None), limited)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 1);
        assert!(repository.inbox_contains(&inbox));
    }

    #[tokio::test]
    async fn the_21st_code_for_a_user_in_24_hours_is_not_sent_and_records_the_inbox_entry() {
        let user_id = Uuid::now_v7();
        let repository = Arc::new(FakeLoginCodeRepository::with(
            (1..=20)
                .map(|hours| sent_hours_ago(user_id, hours))
                .collect(),
        ));
        let limited = request(user_id, Channel::Email, "ana@example.com");
        let inbox = limited.inbox;

        let response = usecase(&repository)
            .handle(&Caller::system(None), limited)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 20);
        assert!(repository.events().is_empty());
        assert!(repository.inbox_contains(&inbox));
    }

    #[tokio::test]
    async fn the_101st_sign_up_code_in_an_hour_is_not_sent_and_records_the_inbox_entry() {
        let repository = Arc::new(FakeLoginCodeRepository::with(codes_sent_by_email(
            LoginCodePurpose::SignUp,
            100,
        )));
        let limited = request(Uuid::now_v7(), Channel::Email, "ana@example.com");
        let inbox = limited.inbox;

        let response = usecase(&repository)
            .handle(&Caller::system(None), limited)
            .await
            .unwrap();

        assert!(response.data.is_none());
        assert_eq!(repository.all().len(), 100);
        assert!(repository.events().is_empty());
        assert!(repository.inbox_contains(&inbox));
    }

    #[tokio::test]
    async fn the_sign_up_codes_by_email_at_their_limit_leave_the_ones_by_whatsapp_open() {
        let repository = Arc::new(FakeLoginCodeRepository::with(codes_sent_by_email(
            LoginCodePurpose::SignUp,
            100,
        )));

        let response = usecase(&repository)
            .handle(
                &Caller::system(None),
                request(Uuid::now_v7(), Channel::WhatsApp, "+5514999999999"),
            )
            .await
            .unwrap();

        assert!(response.data.is_some());
    }

    #[tokio::test]
    async fn only_the_system_sends_a_sign_up_code() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        let result = usecase(&repository)
            .handle(
                &Caller::new(None, CallerKind::Anonymous),
                request(Uuid::now_v7(), Channel::Email, "ana@example.com"),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
        assert!(repository.all().is_empty());
    }
}
