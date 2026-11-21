use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::Channel;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Sender, Target};
use crate::application::ports::recipient_directory::RecipientDirectory;
use crate::application::usecases::require_system;
use crate::enterprise::entities::Delivery;
use crate::enterprise::value_objects::Content;

pub(crate) struct SendMemberAddedRequest {
    pub(crate) inbox: InboxEntry,
    pub(crate) user_id: Uuid,
    pub(crate) company_name: String,
}

pub(crate) struct SendMemberAddedResponse {
    pub(crate) data: Vec<Delivery>,
}

pub(crate) struct SendMemberAddedUseCase {
    sender: Sender,
    recipient_directory: Arc<dyn RecipientDirectory>,
}

impl SendMemberAddedUseCase {
    pub(crate) fn new(sender: Sender, recipient_directory: Arc<dyn RecipientDirectory>) -> Self {
        Self {
            sender,
            recipient_directory,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: SendMemberAddedRequest,
    ) -> Result<SendMemberAddedResponse, UseCaseError> {
        require_system(actor.caller().kind())?;

        if self.sender.is_processed(&request.inbox).await? {
            return Ok(SendMemberAddedResponse { data: Vec::new() });
        }

        let Some(member) = self
            .recipient_directory
            .members(actor.company_id())
            .await?
            .into_iter()
            .find(|member| member.user_id == request.user_id)
        else {
            self.sender.record_inbox(&request.inbox).await?;
            return Ok(SendMemberAddedResponse { data: Vec::new() });
        };

        let targets = vec![
            Target {
                user_id: member.user_id,
                channel: Channel::Email,
                destination: member.email.as_str().to_string(),
            },
            Target {
                user_id: member.user_id,
                channel: Channel::WhatsApp,
                destination: member.phone.as_str().to_string(),
            },
        ];
        let content = Content::MemberAdded {
            company_name: request.company_name,
        };
        let data = self
            .sender
            .deliver(actor.caller(), &request.inbox, targets, &content)
            .await?;

        Ok(SendMemberAddedResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::gateways::fakes::FakeMessageGateway;
    use crate::application::ports::fakes::{FakeRecipients, Person};
    use crate::application::repositories::fakes::FakeDeliveries;
    use crate::enterprise::entities::DeliveryFields;
    use crate::enterprise::value_objects::Template;

    struct Setup {
        repository: Arc<FakeDeliveries>,
        gateway: Arc<FakeMessageGateway>,
        recipients: Arc<FakeRecipients>,
        company_id: Uuid,
        person: Person,
    }

    impl Setup {
        fn new() -> Self {
            let recipients = FakeRecipients::new();
            let company_id = Uuid::now_v7();
            let person = Person::new("bia@example.com", "+5514988887777");
            recipients.add_member(company_id, person.clone());
            Self {
                repository: FakeDeliveries::new(),
                gateway: FakeMessageGateway::new(),
                recipients,
                company_id,
                person,
            }
        }

        fn usecase(&self) -> SendMemberAddedUseCase {
            SendMemberAddedUseCase::new(
                Sender::new(
                    self.repository.clone(),
                    self.gateway.clone(),
                    "Armazém".into(),
                ),
                self.recipients.clone(),
            )
        }

        fn actor(&self) -> Actor {
            Actor::system(None, self.company_id)
        }

        fn request(&self, user_id: Uuid) -> SendMemberAddedRequest {
            SendMemberAddedRequest {
                inbox: InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "notification.MemberAdded",
                },
                user_id,
                company_name: "Fazenda Boa Vista".into(),
            }
        }
    }

    #[tokio::test]
    async fn tells_the_member_by_email_and_whatsapp() {
        let setup = Setup::new();
        let request = setup.request(setup.person.user_id);
        let inbox = request.inbox.clone();

        let response = setup
            .usecase()
            .handle(&setup.actor(), request)
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].channel, Channel::Email);
        assert_eq!(sent[0].destination, "bia@example.com");
        assert_eq!(
            sent[0].subject.as_deref(),
            Some("Você foi adicionado à empresa Fazenda Boa Vista")
        );
        assert_eq!(sent[1].channel, Channel::WhatsApp);
        assert_eq!(sent[1].destination, "+5514988887777");
        assert_eq!(sent[1].subject, None);
        assert_eq!(sent[1].body, sent[0].body);
        assert!(sent.iter().all(|s| s.template == Template::MemberAdded));
        assert_eq!(response.data.len(), 2);
        let state = setup.repository.state();
        assert_eq!(state.deliveries.len(), 2);
        assert_eq!(state.inbox, vec![inbox]);
        assert_eq!(state.actions.len(), 2);
        assert!(
            state
                .actions
                .iter()
                .all(|a| a.company_id.is_none() && a.subject_ids == vec![setup.person.user_id])
        );
    }

    #[tokio::test]
    async fn the_delivery_audit_has_no_company_so_the_company_never_sees_the_destination() {
        let setup = Setup::new();

        setup
            .usecase()
            .handle(&setup.actor(), setup.request(setup.person.user_id))
            .await
            .unwrap();

        let state = setup.repository.state();
        assert_eq!(state.actions.len(), 2);
        for action in &state.actions {
            assert_eq!(action.company_id, None);
            assert_eq!(action.actor, shared_kernel::CallerKind::System);
            assert_eq!(action.personal_fields, vec!["/destination"]);
        }
    }

    #[tokio::test]
    async fn a_user_no_longer_member_gets_nothing_and_the_event_is_recorded() {
        let setup = Setup::new();
        let request = setup.request(Uuid::now_v7());
        let inbox = request.inbox.clone();

        let response = setup
            .usecase()
            .handle(&setup.actor(), request)
            .await
            .unwrap();

        assert!(response.data.is_empty());
        assert!(setup.gateway.sent().is_empty());
        let state = setup.repository.state();
        assert!(state.deliveries.is_empty());
        assert!(state.actions.is_empty());
        assert_eq!(state.inbox, vec![inbox]);
    }

    #[tokio::test]
    async fn a_removed_company_has_no_members_and_gets_nothing() {
        let setup = Setup::new();
        let request = setup.request(setup.person.user_id);

        setup
            .usecase()
            .handle(&Actor::system(None, Uuid::now_v7()), request)
            .await
            .unwrap();

        assert!(setup.gateway.sent().is_empty());
        assert_eq!(setup.repository.state().inbox.len(), 1);
    }

    #[tokio::test]
    async fn a_failed_whatsapp_keeps_the_email_and_the_retry_sends_only_whatsapp() {
        let setup = Setup::new();
        let request = setup.request(setup.person.user_id);
        let inbox = request.inbox.clone();
        setup.gateway.fail_on(Some(Channel::WhatsApp));

        let result = setup.usecase().handle(&setup.actor(), request).await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
        assert_eq!(setup.repository.state().deliveries.len(), 1);
        assert!(setup.repository.state().inbox.is_empty());

        setup.gateway.fail_on(None);
        let retry = SendMemberAddedRequest {
            inbox: inbox.clone(),
            user_id: setup.person.user_id,
            company_name: "Fazenda Boa Vista".into(),
        };
        setup.usecase().handle(&setup.actor(), retry).await.unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1].channel, Channel::WhatsApp);
        let state = setup.repository.state();
        assert_eq!(state.deliveries.len(), 2);
        assert_eq!(state.inbox, vec![inbox]);
    }

    #[tokio::test]
    async fn an_event_already_in_the_inbox_sends_nothing() {
        let setup = Setup::new();
        let request = setup.request(setup.person.user_id);
        setup.repository.state().inbox.push(request.inbox.clone());

        setup
            .usecase()
            .handle(&setup.actor(), request)
            .await
            .unwrap();

        assert!(setup.gateway.sent().is_empty());
    }

    #[tokio::test]
    async fn a_delivery_already_saved_is_not_sent_again() {
        let setup = Setup::new();
        let request = setup.request(setup.person.user_id);
        setup.repository.add(
            Delivery::new(DeliveryFields {
                event_id: request.inbox.event_id,
                user_id: setup.person.user_id,
                channel: Channel::Email,
                destination: "bia@example.com".into(),
                template: Template::MemberAdded,
                provider_message_id: None,
                sent_at: Utc::now(),
            })
            .unwrap(),
        );

        setup
            .usecase()
            .handle(&setup.actor(), request)
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
    }

    #[tokio::test]
    async fn only_the_system_can_send() {
        let setup = Setup::new();
        let user = Actor::user(
            None,
            setup.person.user_id,
            setup.company_id,
            true,
            Default::default(),
        );

        let result = setup
            .usecase()
            .handle(&user, setup.request(setup.person.user_id))
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
    }
}
