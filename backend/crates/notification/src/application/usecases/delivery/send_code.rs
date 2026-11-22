use std::fmt;

use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::{Channel, LoginCodePurpose};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::{Sender, Target};
use crate::application::usecases::require_system;
use crate::enterprise::entities::Delivery;
use crate::enterprise::value_objects::Content;

pub(crate) struct SendCodeRequest {
    pub(crate) inbox: InboxEntry,
    pub(crate) user_id: Uuid,
    pub(crate) purpose: LoginCodePurpose,
    pub(crate) channel: Channel,
    pub(crate) destination: String,
    pub(crate) code: String,
    pub(crate) expires_at: DateTime<Utc>,
}

impl fmt::Debug for SendCodeRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SendCodeRequest")
            .field("inbox", &self.inbox)
            .field("user_id", &self.user_id)
            .field("purpose", &self.purpose)
            .field("channel", &self.channel)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

pub(crate) struct SendCodeResponse {
    pub(crate) data: Vec<Delivery>,
}

pub(crate) struct SendCodeUseCase {
    sender: Sender,
}

impl SendCodeUseCase {
    pub(crate) fn new(sender: Sender) -> Self {
        Self { sender }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: SendCodeRequest,
    ) -> Result<SendCodeResponse, UseCaseError> {
        require_system(caller.kind())?;

        if self.sender.is_processed(&request.inbox).await? || request.expires_at <= Utc::now() {
            return Ok(SendCodeResponse { data: Vec::new() });
        }

        let content = Content::Code {
            purpose: request.purpose,
            code: request.code,
        };
        let target = Target {
            user_id: request.user_id,
            channel: request.channel,
            destination: request.destination,
        };
        let data = self
            .sender
            .deliver(caller, &request.inbox, vec![target], &content)
            .await?;

        Ok(SendCodeResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::Duration;
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::gateways::fakes::FakeMessageGateway;
    use crate::application::repositories::fakes::FakeDeliveries;
    use crate::enterprise::value_objects::Template;

    fn usecase(
        repository: &Arc<FakeDeliveries>,
        gateway: &Arc<FakeMessageGateway>,
    ) -> SendCodeUseCase {
        SendCodeUseCase::new(Sender::new(
            repository.clone(),
            gateway.clone(),
            "Armazém".into(),
        ))
    }

    fn request(channel: Channel) -> SendCodeRequest {
        SendCodeRequest {
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "notification.LoginCodeRequested",
            },
            user_id: Uuid::now_v7(),
            purpose: LoginCodePurpose::Login,
            channel,
            destination: match channel {
                Channel::Email => "ana@example.com".into(),
                Channel::WhatsApp => "+5514999999999".into(),
            },
            code: "123456".into(),
            expires_at: Utc::now() + Duration::minutes(10),
        }
    }

    #[tokio::test]
    async fn sends_the_code_and_saves_the_delivery_with_its_action() {
        let repository = FakeDeliveries::new();
        let gateway = FakeMessageGateway::new();
        let request = request(Channel::Email);
        let inbox = request.inbox.clone();
        let user_id = request.user_id;

        let response = usecase(&repository, &gateway)
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        let sent = gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].destination, "ana@example.com");
        assert_eq!(sent[0].template, Template::LoginCode);
        assert_eq!(
            sent[0].subject.as_deref(),
            Some("Seu código de acesso: 123456")
        );
        assert!(sent[0].body.contains("123456"));
        assert_eq!(response.data.len(), 1);
        assert_eq!(response.data[0].provider_message_id(), Some("msg-1"));
        let state = repository.state();
        assert_eq!(state.deliveries.len(), 1);
        assert_eq!(state.inbox, vec![inbox]);
        let action = &state.actions[0];
        assert_eq!(action.action, "notification.delivery.register");
        assert_eq!(action.entity, "delivery");
        assert_eq!(action.entity_id, state.deliveries[0].id());
        assert_eq!(action.personal_fields, vec!["/destination"]);
        assert_eq!(action.subject_ids, vec![user_id]);
        assert!(action.before.is_none());
        let after = action.after.as_ref().unwrap().to_string();
        assert!(after.contains("login_code"));
        assert!(!after.contains("123456"));
    }

    #[tokio::test]
    async fn sends_by_whatsapp_without_a_subject() {
        let repository = FakeDeliveries::new();
        let gateway = FakeMessageGateway::new();

        usecase(&repository, &gateway)
            .handle(&Caller::system(None), request(Channel::WhatsApp))
            .await
            .unwrap();

        let sent = gateway.sent();
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(sent[0].destination, "+5514999999999");
        assert_eq!(sent[0].subject, None);
    }

    #[tokio::test]
    async fn each_purpose_uses_its_template() {
        for (purpose, template) in [
            (LoginCodePurpose::SignUp, Template::SignUpCode),
            (LoginCodePurpose::ContactChange, Template::ContactChangeCode),
            (LoginCodePurpose::CompanyPurge, Template::CompanyPurgeCode),
            (LoginCodePurpose::UserPurge, Template::UserPurgeCode),
        ] {
            let repository = FakeDeliveries::new();
            let gateway = FakeMessageGateway::new();
            let mut request = request(Channel::Email);
            request.purpose = purpose;

            usecase(&repository, &gateway)
                .handle(&Caller::system(None), request)
                .await
                .unwrap();

            assert_eq!(gateway.sent()[0].template, template);
            assert_eq!(repository.state().deliveries[0].template(), template);
        }
    }

    #[tokio::test]
    async fn an_expired_code_writes_nothing() {
        let repository = FakeDeliveries::new();
        let gateway = FakeMessageGateway::new();
        let mut request = request(Channel::Email);
        request.expires_at = Utc::now() - Duration::seconds(1);

        let response = usecase(&repository, &gateway)
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.data.is_empty());
        assert!(gateway.sent().is_empty());
        let state = repository.state();
        assert!(state.deliveries.is_empty());
        assert!(state.inbox.is_empty());
        assert!(state.actions.is_empty());
    }

    #[tokio::test]
    async fn an_event_already_in_the_inbox_sends_nothing() {
        let repository = FakeDeliveries::new();
        let gateway = FakeMessageGateway::new();
        let request = request(Channel::Email);
        repository.state().inbox.push(request.inbox.clone());

        usecase(&repository, &gateway)
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(gateway.sent().is_empty());
        assert!(repository.state().deliveries.is_empty());
    }

    #[tokio::test]
    async fn a_retry_skips_the_recipient_that_already_has_a_delivery() {
        let repository = FakeDeliveries::new();
        let gateway = FakeMessageGateway::new();
        let request = request(Channel::Email);
        let inbox = request.inbox.clone();
        repository.add(
            Delivery::new(crate::enterprise::entities::DeliveryFields {
                event_id: inbox.event_id,
                user_id: request.user_id,
                channel: Channel::Email,
                destination: "ana@example.com".into(),
                template: Template::LoginCode,
                provider_message_id: None,
                sent_at: Utc::now(),
            })
            .unwrap(),
        );

        usecase(&repository, &gateway)
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(gateway.sent().is_empty());
        let state = repository.state();
        assert_eq!(state.deliveries.len(), 1);
        assert_eq!(state.inbox, vec![inbox]);
    }

    #[tokio::test]
    async fn a_failed_send_returns_the_error_and_writes_nothing() {
        let repository = FakeDeliveries::new();
        let gateway = FakeMessageGateway::new();
        gateway.fail_on(Some(Channel::Email));

        let result = usecase(&repository, &gateway)
            .handle(&Caller::system(None), request(Channel::Email))
            .await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
        let state = repository.state();
        assert!(state.deliveries.is_empty());
        assert!(state.inbox.is_empty());
    }

    #[tokio::test]
    async fn only_the_system_can_send() {
        let repository = FakeDeliveries::new();
        let gateway = FakeMessageGateway::new();

        let result = usecase(&repository, &gateway)
            .handle(
                &Caller::new(None, CallerKind::User(Uuid::now_v7())),
                request(Channel::Email),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
        assert!(gateway.sent().is_empty());
    }

    #[test]
    fn request_debug_hides_the_code_and_destination() {
        let output = format!("{:?}", request(Channel::Email));

        assert!(!output.contains("123456"));
        assert!(!output.contains("ana@example.com"));
    }
}

#[cfg(test)]
mod qa_tests {
    use std::sync::Arc;

    use chrono::Duration;

    use super::*;
    use crate::application::gateways::fakes::FakeMessageGateway;
    use crate::application::repositories::fakes::FakeDeliveries;

    #[tokio::test]
    async fn the_audit_record_never_carries_the_code_or_the_text() {
        let repository = FakeDeliveries::new();
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase = SendCodeUseCase::new(Sender::new(
            repository.clone(),
            gateway.clone(),
            "Armazém".into(),
        ));
        let user_id = Uuid::now_v7();

        usecase
            .handle(
                &Caller::system(None),
                SendCodeRequest {
                    inbox: InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "notification.LoginCodeRequested",
                    },
                    user_id,
                    purpose: LoginCodePurpose::SignUp,
                    channel: Channel::Email,
                    destination: "ana@example.com".into(),
                    code: "987654".into(),
                    expires_at: Utc::now() + Duration::minutes(10),
                },
            )
            .await
            .unwrap();

        let state = repository.state();
        assert_eq!(state.actions.len(), 1);
        let action = serde_json::to_string(&state.actions[0]).unwrap();
        assert!(!action.contains("987654"));
        assert!(!action.contains("Confirme seu cadastro"));
        assert!(action.contains("\"/destination\""));
        assert!(action.contains(&user_id.to_string()));
    }
}
