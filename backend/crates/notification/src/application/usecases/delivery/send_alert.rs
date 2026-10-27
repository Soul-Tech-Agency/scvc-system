use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Outgoing, deliver, owners, require_system};
use crate::application::gateways::message_gateway::MessageGateway;
use crate::application::ports::recipient_directory::{Recipient, RecipientDirectory};
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::content::Content;

pub struct SendAlertRequest {
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub ticket_count: i64,
    pub inbox: InboxEntry,
}

pub struct SendAlertResponse {
    pub data: Vec<Delivery>,
}

pub struct SendAlertUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
    recipient_directory: Arc<dyn RecipientDirectory>,
    message_gateway: Arc<dyn MessageGateway>,
    app_name: String,
}

impl SendAlertUseCase {
    pub fn new(
        delivery_repository: Arc<dyn DeliveryRepository>,
        recipient_directory: Arc<dyn RecipientDirectory>,
        message_gateway: Arc<dyn MessageGateway>,
        app_name: String,
    ) -> Self {
        Self {
            delivery_repository,
            recipient_directory,
            message_gateway,
            app_name,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SendAlertRequest,
    ) -> Result<SendAlertResponse, UseCaseError> {
        require_system(actor)?;
        if self
            .delivery_repository
            .inbox_contains(&request.inbox)
            .await?
        {
            return Ok(SendAlertResponse { data: Vec::new() });
        }

        let members = self.recipient_directory.members(actor.company_id()).await?;
        let recipients: Vec<&Recipient> = match members
            .iter()
            .find(|member| member.recipient.user_id == request.responsible_user_id)
        {
            Some(responsible) => vec![&responsible.recipient],
            None => owners(&members).collect(),
        };
        let content = Content::TicketsAwaitingStock {
            scale_name: request.scale_name,
            ticket_count: request.ticket_count,
        };
        let outgoing = recipients
            .into_iter()
            .filter_map(|recipient| Outgoing::by_whatsapp(recipient, content.clone()))
            .collect();

        let deliveries = deliver(
            actor,
            self.delivery_repository.as_ref(),
            self.message_gateway.as_ref(),
            &self.app_name,
            &request.inbox,
            outgoing,
        )
        .await?;

        Ok(SendAlertResponse { data: deliveries })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{
        APP_NAME, ana, bruno, carla, inbox, member, owner, user_actor,
    };
    use crate::enterprise::value_objects::delivery::template::Template;

    struct Setup {
        repository: Arc<FakeDeliveryRepository>,
        gateway: Arc<FakeMessageGateway>,
        usecase: SendAlertUseCase,
    }

    fn setup(directory: FakeRecipientDirectory) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase = SendAlertUseCase::new(
            repository.clone(),
            Arc::new(directory),
            gateway.clone(),
            APP_NAME.to_string(),
        );
        Setup {
            repository,
            gateway,
            usecase,
        }
    }

    fn request(responsible_user_id: Uuid) -> SendAlertRequest {
        SendAlertRequest {
            scale_name: "Entrada".to_string(),
            responsible_user_id,
            ticket_count: 3,
            inbox: inbox("notification.TicketsAwaitingStockDetected"),
        }
    }

    #[tokio::test]
    async fn alerts_the_scale_responsible_by_whatsapp_only() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&bruno), member(&ana)]),
        );

        let deliveries = setup
            .usecase
            .handle(&Actor::system(None, company_id), request(ana.user_id))
            .await
            .unwrap()
            .data;

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(sent[0].destination, "+5514999999999");
        assert_eq!(sent[0].template, Template::TicketsAwaitingStock);
        assert_eq!(
            sent[0].body,
            "Balança Entrada: 3 tickets estão há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no Safra."
        );
        assert_eq!(deliveries[0].user_id(), ana.user_id);
        assert_eq!(setup.repository.actions()[0].company_id, Some(company_id));
    }

    #[tokio::test]
    async fn ac33_nothing_goes_to_a_responsible_with_an_unproven_phone_and_the_event_is_done() {
        let company_id = Uuid::now_v7();
        let (mut ana, bruno) = (ana(), bruno());
        ana.phone_proven = false;
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&bruno), member(&ana)]),
        );
        let request = request(ana.user_id);
        let entry = request.inbox;

        let deliveries = setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await
            .unwrap()
            .data;

        assert!(deliveries.is_empty());
        assert!(setup.gateway.sent().is_empty());
        assert!(setup.repository.all().is_empty());
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn alerts_the_owners_when_the_responsible_is_no_longer_a_member() {
        let company_id = Uuid::now_v7();
        let (bruno, carla) = (bruno(), carla());
        let setup = setup(FakeRecipientDirectory::default().with_members(
            company_id,
            vec![owner(&bruno), owner(&carla), member(&ana())],
        ));

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(Uuid::now_v7()))
            .await
            .unwrap();

        let destinations: Vec<String> = setup
            .gateway
            .sent()
            .into_iter()
            .map(|message| message.destination)
            .collect();
        assert_eq!(destinations, ["+5514988888888", "+5514977777777"]);
    }

    #[tokio::test]
    async fn the_responsible_in_another_company_does_not_count() {
        let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&bruno)])
                .with_members(other_company, vec![member(&ana)]),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(ana.user_id))
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].destination, "+5514988888888");
    }

    #[tokio::test]
    async fn a_removed_company_records_only_the_inbox_entry() {
        let setup = setup(FakeRecipientDirectory::default());
        let request = request(Uuid::now_v7());
        let entry = request.inbox;

        setup
            .usecase
            .handle(&Actor::system(None, Uuid::now_v7()), request)
            .await
            .unwrap();

        assert!(setup.gateway.sent().is_empty());
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn an_event_already_in_the_inbox_sends_nothing() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]));
        let first = request(ana.user_id);
        let again = SendAlertRequest {
            inbox: first.inbox,
            ..request(ana.user_id)
        };
        let actor = Actor::system(None, company_id);
        setup.usecase.handle(&actor, first).await.unwrap();

        setup.usecase.handle(&actor, again).await.unwrap();

        assert_eq!(setup.gateway.sent().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_sends_it() {
        let company_id = Uuid::now_v7();
        let setup = setup(FakeRecipientDirectory::default());

        assert!(matches!(
            setup
                .usecase
                .handle(&user_actor(company_id), request(Uuid::now_v7()))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }

    #[tokio::test]
    async fn rejects_an_alert_without_tickets_and_sends_nothing() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        for ticket_count in [0, -1] {
            let setup = setup(
                FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]),
            );
            let request = SendAlertRequest {
                ticket_count,
                ..request(ana.user_id)
            };
            let entry = request.inbox;

            let result = setup
                .usecase
                .handle(&Actor::system(None, company_id), request)
                .await;

            assert!(
                matches!(
                    result,
                    Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                        field: "ticket_count",
                        ..
                    }))
                ),
                "{ticket_count}"
            );
            assert!(setup.gateway.sent().is_empty());
            assert!(setup.repository.all().is_empty());
            assert!(!setup.repository.inbox_has(&entry));
        }
    }

    #[tokio::test]
    async fn the_alert_of_one_ticket_is_in_the_singular() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]));

        setup
            .usecase
            .handle(
                &Actor::system(None, company_id),
                SendAlertRequest {
                    ticket_count: 1,
                    ..request(ana.user_id)
                },
            )
            .await
            .unwrap();

        assert_eq!(
            setup.gateway.sent()[0].body,
            "Balança Entrada: 1 ticket está há mais de 24 horas sem entrar no estoque. Confira os vínculos de produtor e produto no Safra."
        );
    }

    #[tokio::test]
    async fn the_responsible_who_is_not_an_owner_is_the_only_one_alerted_even_with_owners_present()
    {
        let company_id = Uuid::now_v7();
        let (ana, bruno, carla) = (ana(), bruno(), carla());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&bruno), owner(&carla), member(&ana)]),
        );

        let deliveries = setup
            .usecase
            .handle(&Actor::system(None, company_id), request(ana.user_id))
            .await
            .unwrap()
            .data;

        assert_eq!(deliveries.len(), 1);
        assert_eq!(deliveries[0].user_id(), ana.user_id);
        assert_eq!(setup.repository.actions()[0].subject_ids, [ana.user_id]);
    }
}
