use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::Channel;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Sender, Target};
use crate::application::ports::recipient_directory::{MemberRecipient, RecipientDirectory};
use crate::application::usecases::require_system;
use crate::enterprise::entities::Delivery;
use crate::enterprise::value_objects::Content;

pub(crate) struct SendAlertRequest {
    pub(crate) inbox: InboxEntry,
    pub(crate) scale_name: String,
    pub(crate) responsible_user_id: Uuid,
    pub(crate) ticket_count: i64,
}

pub(crate) struct SendAlertResponse {
    pub(crate) data: Vec<Delivery>,
}

pub(crate) struct SendAlertUseCase {
    sender: Sender,
    recipient_directory: Arc<dyn RecipientDirectory>,
}

impl SendAlertUseCase {
    pub(crate) fn new(sender: Sender, recipient_directory: Arc<dyn RecipientDirectory>) -> Self {
        Self {
            sender,
            recipient_directory,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: SendAlertRequest,
    ) -> Result<SendAlertResponse, UseCaseError> {
        require_system(actor.caller().kind())?;

        if self.sender.is_processed(&request.inbox).await? {
            return Ok(SendAlertResponse { data: Vec::new() });
        }

        let members = self.recipient_directory.members(actor.company_id()).await?;
        let recipients = recipients(members, request.responsible_user_id);
        if recipients.is_empty() {
            self.sender.record_inbox(&request.inbox).await?;
            return Ok(SendAlertResponse { data: Vec::new() });
        }

        let targets = recipients
            .into_iter()
            .map(|member| Target {
                user_id: member.user_id,
                channel: Channel::WhatsApp,
                destination: member.phone.as_str().to_string(),
            })
            .collect();
        let content = Content::TicketsAwaitingStock {
            scale_name: request.scale_name,
            ticket_count: request.ticket_count,
        };
        let data = self
            .sender
            .deliver(actor.caller(), &request.inbox, targets, &content)
            .await?;

        Ok(SendAlertResponse { data })
    }
}

fn recipients(members: Vec<MemberRecipient>, responsible_user_id: Uuid) -> Vec<MemberRecipient> {
    if members.iter().any(|m| m.user_id == responsible_user_id) {
        members
            .into_iter()
            .filter(|m| m.user_id == responsible_user_id)
            .collect()
    } else {
        members.into_iter().filter(|m| m.owner).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::gateways::fakes::FakeMessageGateway;
    use crate::application::ports::fakes::{FakeRecipients, Person};
    use crate::application::repositories::fakes::FakeDeliveries;
    use crate::enterprise::value_objects::Template;

    struct Setup {
        repository: Arc<FakeDeliveries>,
        gateway: Arc<FakeMessageGateway>,
        recipients: Arc<FakeRecipients>,
        company_id: Uuid,
        responsible: Person,
        owner: Person,
        second_owner: Person,
    }

    impl Setup {
        fn new() -> Self {
            let recipients = FakeRecipients::new();
            let company_id = Uuid::now_v7();
            let responsible = Person::new("bia@example.com", "+5514988887777");
            let owner = Person {
                owner: true,
                ..Person::new("ana@example.com", "+5514999999999")
            };
            let second_owner = Person {
                owner: true,
                ..Person::new("caio@example.com", "+5514977776666")
            };
            Self {
                repository: FakeDeliveries::new(),
                gateway: FakeMessageGateway::new(),
                recipients,
                company_id,
                responsible,
                owner,
                second_owner,
            }
        }

        fn with_members(self, responsible_is_member: bool) -> Self {
            if responsible_is_member {
                self.recipients
                    .add_member(self.company_id, self.responsible.clone());
            }
            self.recipients
                .add_member(self.company_id, self.owner.clone());
            self.recipients
                .add_member(self.company_id, self.second_owner.clone());
            self
        }

        fn usecase(&self) -> SendAlertUseCase {
            SendAlertUseCase::new(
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

        fn request(&self, ticket_count: i64) -> SendAlertRequest {
            SendAlertRequest {
                inbox: InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "notification.TicketsAwaitingStockDetected",
                },
                scale_name: "Entrada".into(),
                responsible_user_id: self.responsible.user_id,
                ticket_count,
            }
        }
    }

    #[tokio::test]
    async fn sends_to_the_responsible_by_whatsapp_only() {
        let setup = Setup::new().with_members(true);
        let request = setup.request(1);
        let inbox = request.inbox.clone();

        let response = setup
            .usecase()
            .handle(&setup.actor(), request)
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(sent[0].destination, "+5514988887777");
        assert_eq!(sent[0].template, Template::TicketsAwaitingStock);
        assert_eq!(sent[0].subject, None);
        assert_eq!(
            sent[0].body,
            "Balança Entrada: 1 ticket está há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no Armazém."
        );
        assert_eq!(response.data.len(), 1);
        let state = setup.repository.state();
        assert_eq!(state.inbox, vec![inbox]);
        assert_eq!(state.actions.len(), 1);
        assert_eq!(state.actions[0].company_id, None);
        assert_eq!(
            state.actions[0].subject_ids,
            vec![setup.responsible.user_id]
        );
    }

    #[tokio::test]
    async fn a_responsible_no_longer_member_sends_to_every_owner() {
        let setup = Setup::new().with_members(false);

        setup
            .usecase()
            .handle(&setup.actor(), setup.request(4))
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        let mut destinations: Vec<&str> = sent.iter().map(|s| s.destination.as_str()).collect();
        destinations.sort_unstable();
        assert_eq!(destinations, vec!["+5514977776666", "+5514999999999"]);
        assert!(sent.iter().all(|s| s.channel == Channel::WhatsApp));
        assert!(sent[0].body.starts_with("Balança Entrada: 4 tickets estão"));
        assert_eq!(setup.repository.state().deliveries.len(), 2);
    }

    #[tokio::test]
    async fn the_delivery_audit_has_no_company_so_the_company_never_sees_the_destination() {
        let setup = Setup::new().with_members(false);

        setup
            .usecase()
            .handle(&setup.actor(), setup.request(3))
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
    async fn a_removed_company_records_only_the_inbox_entry() {
        let setup = Setup::new();
        let request = setup.request(2);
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
    async fn a_failed_send_keeps_the_delivered_owner_and_the_retry_sends_the_other() {
        let setup = Setup::new().with_members(false);
        let request = setup.request(2);
        let inbox = request.inbox.clone();
        setup.repository.add(
            Delivery::new(crate::enterprise::entities::DeliveryFields {
                event_id: inbox.event_id,
                user_id: setup.owner.user_id,
                channel: Channel::WhatsApp,
                destination: "+5514999999999".into(),
                template: Template::TicketsAwaitingStock,
                provider_message_id: None,
                sent_at: chrono::Utc::now(),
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
        assert_eq!(sent[0].destination, "+5514977776666");
        assert_eq!(setup.repository.state().inbox, vec![inbox]);
    }

    #[tokio::test]
    async fn a_gateway_failure_returns_the_error_without_the_inbox_entry() {
        let setup = Setup::new().with_members(true);
        setup.gateway.fail_on(Some(Channel::WhatsApp));

        let result = setup
            .usecase()
            .handle(&setup.actor(), setup.request(1))
            .await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
        assert!(setup.repository.state().inbox.is_empty());
    }

    #[tokio::test]
    async fn an_event_already_in_the_inbox_sends_nothing() {
        let setup = Setup::new().with_members(true);
        let request = setup.request(1);
        setup.repository.state().inbox.push(request.inbox.clone());

        setup
            .usecase()
            .handle(&setup.actor(), request)
            .await
            .unwrap();

        assert!(setup.gateway.sent().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_can_send() {
        let setup = Setup::new().with_members(true);
        let user = Actor::user(
            None,
            setup.owner.user_id,
            setup.company_id,
            true,
            Default::default(),
        );

        let result = setup.usecase().handle(&user, setup.request(1)).await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
    }
}

#[cfg(test)]
mod qa_tests {
    use super::*;
    use crate::application::gateways::fakes::FakeMessageGateway;
    use crate::application::ports::fakes::{FakeRecipients, Person};
    use crate::application::repositories::fakes::FakeDeliveries;

    #[tokio::test]
    async fn a_responsible_who_is_an_owner_gets_one_message_and_the_other_owners_none() {
        let recipients = FakeRecipients::new();
        let company_id = Uuid::now_v7();
        let responsible = Person {
            owner: true,
            ..Person::new("ana@example.com", "+5514999999999")
        };
        let other_owner = Person {
            owner: true,
            ..Person::new("caio@example.com", "+5514977776666")
        };
        recipients.add_member(company_id, responsible.clone());
        recipients.add_member(company_id, other_owner);
        let gateway = FakeMessageGateway::new();
        let usecase = SendAlertUseCase::new(
            Sender::new(FakeDeliveries::new(), gateway.clone(), "Armazém".into()),
            recipients,
        );

        let response = usecase
            .handle(
                &Actor::system(None, company_id),
                SendAlertRequest {
                    inbox: InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "notification.TicketsAwaitingStockDetected",
                    },
                    scale_name: "Saída".into(),
                    responsible_user_id: responsible.user_id,
                    ticket_count: 2,
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        let sent = gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].destination, "+5514999999999");
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(sent[0].subject, None);
        assert_eq!(
            sent[0].body,
            "Balança Saída: 2 tickets estão há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no Armazém."
        );
    }
}
