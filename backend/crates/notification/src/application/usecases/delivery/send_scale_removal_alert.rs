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

pub struct SendScaleRemovalAlertRequest {
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub scale_code: String,
    pub inbox: InboxEntry,
}

pub struct SendScaleRemovalAlertResponse {
    pub data: Vec<Delivery>,
}

pub struct SendScaleRemovalAlertUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
    recipient_directory: Arc<dyn RecipientDirectory>,
    message_gateway: Arc<dyn MessageGateway>,
    app_name: String,
}

impl SendScaleRemovalAlertUseCase {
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
        request: SendScaleRemovalAlertRequest,
    ) -> Result<SendScaleRemovalAlertResponse, UseCaseError> {
        require_system(actor)?;
        if self
            .delivery_repository
            .inbox_contains(&request.inbox)
            .await?
        {
            return Ok(SendScaleRemovalAlertResponse { data: Vec::new() });
        }

        let members = self.recipient_directory.members(actor.company_id()).await?;
        let recipients: Vec<&Recipient> = match members
            .iter()
            .find(|member| member.recipient.user_id == request.responsible_user_id)
        {
            Some(responsible) => vec![&responsible.recipient],
            None => owners(&members).collect(),
        };
        let content = Content::TicketRemovedAtScale {
            scale_name: request.scale_name,
            scale_code: request.scale_code,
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

        Ok(SendScaleRemovalAlertResponse { data: deliveries })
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
        APP_NAME, ana, bruno, inbox, member, owner, user_actor,
    };
    use crate::enterprise::value_objects::delivery::template::Template;

    fn setup(
        directory: FakeRecipientDirectory,
    ) -> (
        Arc<FakeDeliveryRepository>,
        Arc<FakeMessageGateway>,
        SendScaleRemovalAlertUseCase,
    ) {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase = SendScaleRemovalAlertUseCase::new(
            repository.clone(),
            Arc::new(directory),
            gateway.clone(),
            APP_NAME.to_string(),
        );
        (repository, gateway, usecase)
    }

    fn request(responsible_user_id: Uuid) -> SendScaleRemovalAlertRequest {
        SendScaleRemovalAlertRequest {
            scale_name: "Entrada".to_string(),
            responsible_user_id,
            scale_code: "48213".to_string(),
            inbox: inbox("notification.TicketRemovedAtScaleDetected"),
        }
    }

    #[tokio::test]
    async fn tells_the_responsible_by_whatsapp_only_with_the_ticket_and_the_scale() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let (repository, gateway, usecase) = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&bruno), member(&ana)]),
        );
        let request = request(ana.user_id);
        let entry = request.inbox;

        let deliveries = usecase
            .handle(&Actor::system(None, company_id), request)
            .await
            .unwrap()
            .data;

        let sent = gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(sent[0].template, Template::TicketRemovedAtScale);
        assert_eq!(
            sent[0].body,
            "O ticket 48213 da balança Entrada foi excluído na balança e continua no sistema."
        );
        assert_eq!(deliveries[0].user_id(), ana.user_id);
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn goes_to_the_owners_when_the_responsible_is_no_longer_a_member() {
        let company_id = Uuid::now_v7();
        let bruno = bruno();
        let (_, gateway, usecase) =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&bruno)]));

        usecase
            .handle(&Actor::system(None, company_id), request(Uuid::now_v7()))
            .await
            .unwrap();

        assert_eq!(gateway.sent().len(), 1);
        assert_eq!(gateway.sent()[0].destination, "+5514988888888");
    }

    #[tokio::test]
    async fn an_unproven_phone_gets_nothing_and_the_event_is_done() {
        let company_id = Uuid::now_v7();
        let mut ana = ana();
        ana.phone_proven = false;
        let (repository, gateway, usecase) =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]));
        let request = request(ana.user_id);
        let entry = request.inbox;

        let deliveries = usecase
            .handle(&Actor::system(None, company_id), request)
            .await
            .unwrap()
            .data;

        assert!(deliveries.is_empty());
        assert!(gateway.sent().is_empty());
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn an_event_already_handled_sends_nothing_again() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let (_, gateway, usecase) =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]));
        let first = request(ana.user_id);
        let repeat = SendScaleRemovalAlertRequest {
            inbox: first.inbox,
            ..request(ana.user_id)
        };
        let actor = Actor::system(None, company_id);

        usecase.handle(&actor, first).await.unwrap();
        usecase.handle(&actor, repeat).await.unwrap();

        assert_eq!(gateway.sent().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_may_send_it() {
        let company_id = Uuid::now_v7();
        let (_, gateway, usecase) = setup(FakeRecipientDirectory::default());

        let result = usecase
            .handle(&user_actor(company_id), request(Uuid::now_v7()))
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
        assert!(gateway.sent().is_empty());
    }
}
