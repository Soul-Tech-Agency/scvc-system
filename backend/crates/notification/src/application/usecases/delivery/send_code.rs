use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::{Channel, LoginCodePurpose};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::{Outgoing, deliver, require_system};
use crate::application::gateways::message_gateway::{MessageGateway, SendFailure};
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::code::Code;
use crate::enterprise::value_objects::delivery::content::Content;
use crate::enterprise::value_objects::delivery::destination::Destination;

pub struct SendCodeRequest {
    pub user_id: Uuid,
    pub purpose: LoginCodePurpose,
    pub channel: Channel,
    pub destination: String,
    pub code: String,
    pub expires_at: DateTime<Utc>,
    /// Whether an earlier try of the event failed.
    pub retried: bool,
    pub inbox: InboxEntry,
}

pub struct SendCodeResponse {
    pub data: Vec<Delivery>,
}

pub struct SendCodeUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
    message_gateway: Arc<dyn MessageGateway>,
    app_name: String,
}

impl SendCodeUseCase {
    pub fn new(
        delivery_repository: Arc<dyn DeliveryRepository>,
        message_gateway: Arc<dyn MessageGateway>,
        app_name: String,
    ) -> Self {
        Self {
            delivery_repository,
            message_gateway,
            app_name,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: SendCodeRequest,
    ) -> Result<SendCodeResponse, UseCaseError> {
        require_system(caller)?;
        if self
            .delivery_repository
            .inbox_contains(&request.inbox)
            .await?
            || request.expires_at <= Utc::now()
        {
            return Ok(SendCodeResponse { data: Vec::new() });
        }

        let outgoing = Outgoing {
            user_id: request.user_id,
            destination: Destination::new(request.channel, &request.destination)?,
            content: Content::code(request.purpose, Code::new(&request.code)?),
        };

        let sent = deliver(
            caller,
            self.delivery_repository.as_ref(),
            self.message_gateway.as_ref(),
            &self.app_name,
            &request.inbox,
            vec![outgoing],
        )
        .await;
        if let Err(error) = &sent
            && request.retried
            && SendFailure::of(error) == Some(SendFailure::Refused)
        {
            self.delivery_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(SendCodeResponse { data: Vec::new() });
        }

        Ok(SendCodeResponse { data: sent? })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use shared_kernel::{CallerKind, DomainError};

    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{APP_NAME, inbox};
    use crate::enterprise::value_objects::delivery::template::Template;

    struct Setup {
        repository: Arc<FakeDeliveryRepository>,
        gateway: Arc<FakeMessageGateway>,
        usecase: SendCodeUseCase,
    }

    fn setup() -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase =
            SendCodeUseCase::new(repository.clone(), gateway.clone(), APP_NAME.to_string());
        Setup {
            repository,
            gateway,
            usecase,
        }
    }

    fn request(purpose: LoginCodePurpose, channel: Channel, destination: &str) -> SendCodeRequest {
        SendCodeRequest {
            user_id: Uuid::now_v7(),
            purpose,
            channel,
            destination: destination.to_string(),
            code: "123456".to_string(),
            expires_at: Utc::now() + TimeDelta::minutes(10),
            retried: false,
            inbox: inbox("notification.LoginCodeRequested"),
        }
    }

    #[tokio::test]
    async fn sends_a_login_code_by_email_to_the_destination_of_the_event() {
        let setup = setup();
        let request = request(LoginCodePurpose::Login, Channel::Email, "ana@example.com");
        let user_id = request.user_id;

        let deliveries = setup
            .usecase
            .handle(&Caller::system(None), request)
            .await
            .unwrap()
            .data;

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::Email);
        assert_eq!(sent[0].destination, "ana@example.com");
        assert_eq!(sent[0].template, Template::LoginCode);
        assert_eq!(
            sent[0].subject.as_deref(),
            Some("Seu código de acesso: 123456")
        );
        assert_eq!(deliveries.len(), 1);
        assert_eq!(deliveries[0].user_id(), user_id);
        assert_eq!(deliveries[0].template(), Template::LoginCode);
    }

    #[tokio::test]
    async fn sends_a_sign_up_code_by_whatsapp_to_the_phone() {
        let setup = setup();

        setup
            .usecase
            .handle(
                &Caller::system(None),
                request(
                    LoginCodePurpose::SignUp,
                    Channel::WhatsApp,
                    "+5514999999999",
                ),
            )
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(sent[0].destination, "+5514999999999");
        assert_eq!(sent[0].template, Template::SignUpCode);
        assert_eq!(sent[0].subject, None);
        assert!(
            sent[0]
                .body
                .starts_with("123456 é o seu código para confirmar o cadastro")
        );
    }

    #[tokio::test]
    async fn uses_the_template_of_each_purpose() {
        for (purpose, template) in [
            (LoginCodePurpose::Login, Template::LoginCode),
            (LoginCodePurpose::SignUp, Template::SignUpCode),
            (LoginCodePurpose::ContactChange, Template::ContactChangeCode),
            (LoginCodePurpose::CompanyPurge, Template::CompanyPurgeCode),
        ] {
            let setup = setup();

            setup
                .usecase
                .handle(
                    &Caller::system(None),
                    request(purpose, Channel::Email, "ana@example.com"),
                )
                .await
                .unwrap();

            assert_eq!(setup.gateway.sent()[0].template, template);
        }
    }

    #[tokio::test]
    async fn the_delivery_and_its_audit_record_never_hold_the_code() {
        let setup = setup();

        let deliveries = setup
            .usecase
            .handle(
                &Caller::system(None),
                request(LoginCodePurpose::Login, Channel::Email, "ana@example.com"),
            )
            .await
            .unwrap()
            .data;

        assert!(!format!("{:?}", deliveries[0]).contains("123456"));
        let action = serde_json::to_string(&setup.repository.actions()[0]).unwrap();
        assert!(!action.contains("123456"));
        assert_eq!(setup.repository.actions()[0].company_id, None);
    }

    #[tokio::test]
    async fn an_expired_code_writes_nothing() {
        let setup = setup();
        let request = SendCodeRequest {
            expires_at: Utc::now() - TimeDelta::seconds(1),
            ..request(LoginCodePurpose::Login, Channel::Email, "ana@example.com")
        };
        let entry = request.inbox;

        let deliveries = setup
            .usecase
            .handle(&Caller::system(None), request)
            .await
            .unwrap()
            .data;

        assert!(deliveries.is_empty());
        assert!(setup.gateway.sent().is_empty());
        assert!(setup.repository.all().is_empty());
        assert!(!setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn an_event_already_in_the_inbox_sends_nothing() {
        let setup = setup();
        let first = request(LoginCodePurpose::Login, Channel::Email, "ana@example.com");
        let again = SendCodeRequest {
            inbox: first.inbox,
            ..request(LoginCodePurpose::Login, Channel::Email, "ana@example.com")
        };
        setup
            .usecase
            .handle(&Caller::system(None), first)
            .await
            .unwrap();

        setup
            .usecase
            .handle(&Caller::system(None), again)
            .await
            .unwrap();

        assert_eq!(setup.gateway.sent().len(), 1);
    }

    #[tokio::test]
    async fn a_destination_that_does_not_match_the_channel_is_invalid() {
        let setup = setup();

        let result = setup
            .usecase
            .handle(
                &Caller::system(None),
                request(
                    LoginCodePurpose::Login,
                    Channel::WhatsApp,
                    "ana@example.com",
                ),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "phone",
                ..
            }))
        ));
        assert!(setup.gateway.sent().is_empty());
    }

    #[tokio::test]
    async fn a_failed_send_is_an_error_so_the_event_is_tried_again() {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let usecase = SendCodeUseCase::new(
            repository.clone(),
            Arc::new(FakeMessageGateway::failing_after(0)),
            APP_NAME.to_string(),
        );
        let request = request(LoginCodePurpose::Login, Channel::Email, "ana@example.com");
        let entry = request.inbox;

        let result = usecase.handle(&Caller::system(None), request).await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
        assert!(repository.all().is_empty());
        assert!(!repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn a_refusal_ends_an_event_tried_before_and_a_send_that_times_out_is_tried_again() {
        for (failure, ended) in [(SendFailure::Refused, true), (SendFailure::TimedOut, false)] {
            let repository = Arc::new(FakeDeliveryRepository::default());
            let usecase = SendCodeUseCase::new(
                repository.clone(),
                Arc::new(FakeMessageGateway::failing_with(
                    failure,
                    &["ana@example.com"],
                )),
                APP_NAME.to_string(),
            );
            let mut request = request(LoginCodePurpose::Login, Channel::Email, "ana@example.com");
            request.retried = true;
            let entry = request.inbox;

            let result = usecase.handle(&Caller::system(None), request).await;

            assert_eq!(result.is_ok(), ended, "{failure}");
            assert_eq!(repository.inbox_has(&entry), ended, "{failure}");
            assert!(repository.all().is_empty());
        }
    }

    #[tokio::test]
    async fn a_code_refused_in_its_first_try_is_sent_in_the_second_however_late_the_first_was() {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let mut entry = inbox("notification.LoginCodeRequested");
        entry.event_id = Uuid::parse_str("0190a8a8-7b1c-7c3e-8f00-0000000000a1").unwrap();
        let refusing = FakeMessageGateway::failing_with(SendFailure::Refused, &["ana@example.com"]);

        let mut results = Vec::new();
        for (retried, gateway) in [(false, refusing), (true, FakeMessageGateway::default())] {
            let usecase =
                SendCodeUseCase::new(repository.clone(), Arc::new(gateway), APP_NAME.to_string());
            let mut request = request(LoginCodePurpose::Login, Channel::Email, "ana@example.com");
            request.retried = retried;
            request.inbox = entry;
            let sent = usecase.handle(&Caller::system(None), request).await;
            results.push((sent.is_ok(), repository.inbox_has(&entry)));
        }

        assert_eq!(results, [(false, false), (true, true)]);
        assert_eq!(repository.all().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_sends_codes() {
        let setup = setup();

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &Caller::new(None, CallerKind::Anonymous),
                    request(LoginCodePurpose::Login, Channel::Email, "ana@example.com"),
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert!(setup.gateway.sent().is_empty());
    }
}
