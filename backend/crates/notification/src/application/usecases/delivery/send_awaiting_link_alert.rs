use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Outgoing, deliver, require_system, responsible_or_owners};
use crate::application::gateways::message_gateway::MessageGateway;
use crate::application::ports::recipient_directory::RecipientDirectory;
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::awaiting_link::{
    MissingProducer, MissingProduct, Personal, links_url,
};
use crate::enterprise::value_objects::delivery::content::Content;

pub struct SendAwaitingLinkAlertRequest {
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub scale_code: String,
    pub second_weighing_at: DateTime<Utc>,
    pub producer_name: Option<String>,
    pub missing_product: Option<MissingProduct>,
    pub missing_producer: Option<MissingProducer>,
    pub held: bool,
    pub inbox: InboxEntry,
}

pub struct SendAwaitingLinkAlertResponse {
    pub data: Vec<Delivery>,
}

pub struct SendAwaitingLinkAlertUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
    recipient_directory: Arc<dyn RecipientDirectory>,
    message_gateway: Arc<dyn MessageGateway>,
    app_name: String,
    app_url: String,
}

impl SendAwaitingLinkAlertUseCase {
    pub fn new(
        delivery_repository: Arc<dyn DeliveryRepository>,
        recipient_directory: Arc<dyn RecipientDirectory>,
        message_gateway: Arc<dyn MessageGateway>,
        app_name: String,
        app_url: String,
    ) -> Self {
        Self {
            delivery_repository,
            recipient_directory,
            message_gateway,
            app_name,
            app_url,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SendAwaitingLinkAlertRequest,
    ) -> Result<SendAwaitingLinkAlertResponse, UseCaseError> {
        require_system(actor)?;
        if self
            .delivery_repository
            .inbox_contains(&request.inbox)
            .await?
        {
            return Ok(SendAwaitingLinkAlertResponse { data: Vec::new() });
        }

        let members = self.recipient_directory.members(actor.company_id()).await?;
        let content = Content::TicketAwaitingLink {
            scale_name: request.scale_name,
            scale_code: request.scale_code,
            second_weighing_at: request.second_weighing_at,
            producer_name: request.producer_name.map(Personal::new),
            missing_product: request.missing_product,
            missing_producer: request.missing_producer,
            held: request.held,
            link: links_url(&self.app_url, request.scale_id),
        };
        let outgoing = responsible_or_owners(&members, request.responsible_user_id)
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

        Ok(SendAwaitingLinkAlertResponse { data: deliveries })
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
        usecase: SendAwaitingLinkAlertUseCase,
    }

    fn setup(directory: FakeRecipientDirectory) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase = SendAwaitingLinkAlertUseCase::new(
            repository.clone(),
            Arc::new(directory),
            gateway.clone(),
            APP_NAME.to_string(),
            "https://app.example.com".to_string(),
        );
        Setup {
            repository,
            gateway,
            usecase,
        }
    }

    fn request(responsible_user_id: Uuid) -> SendAwaitingLinkAlertRequest {
        SendAwaitingLinkAlertRequest {
            scale_id: Uuid::nil(),
            scale_name: "Entrada".to_string(),
            responsible_user_id,
            scale_code: "4512".to_string(),
            second_weighing_at: "2026-10-30T15:05:00Z".parse().unwrap(),
            producer_name: Some("João da Silva".to_string()),
            missing_product: Some(MissingProduct {
                code: "SOJA01".to_string(),
                name: Some("Soja".to_string()),
            }),
            missing_producer: None,
            held: false,
            inbox: inbox("notification.TicketAwaitingLinkDetected"),
        }
    }

    #[tokio::test]
    async fn tells_the_scale_responsible_by_whatsapp_with_the_link() {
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
        assert_eq!(sent[0].template, Template::TicketAwaitingLink);
        assert_eq!(
            sent[0].body,
            "Balança Entrada: o ticket nº 4512 de 30/10/2026 às 12:05, produtor João da Silva, está aguardando vínculo. Falta vincular: produto «Soja» (código SOJA01). Vincule em: https://app.example.com/balanca/tickets?situacao=awaiting_links&balanca=00000000-0000-0000-0000-000000000000&periodo=todos"
        );
        assert_eq!(deliveries[0].user_id(), ana.user_id);
    }

    #[tokio::test]
    async fn goes_to_the_owners_when_the_responsible_is_no_longer_a_member() {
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
    async fn the_responsible_in_another_company_does_not_count_and_no_other_member_gets_the_name() {
        let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
        let (ana, bruno, carla) = (ana(), bruno(), carla());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&bruno), member(&carla)])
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
    async fn a_responsible_without_a_proven_phone_falls_back_to_the_owners() {
        let company_id = Uuid::now_v7();
        let (mut ana, bruno) = (ana(), bruno());
        ana.phone_proven = false;
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&bruno), member(&ana)]),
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
    async fn nothing_is_sent_and_the_event_is_done_when_no_one_has_a_proven_phone() {
        let company_id = Uuid::now_v7();
        let (mut ana, mut bruno) = (ana(), bruno());
        ana.phone_proven = false;
        bruno.phone_proven = false;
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
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn a_company_without_members_records_only_the_inbox_entry() {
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
        let again = SendAwaitingLinkAlertRequest {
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
    async fn rejects_an_alert_with_nothing_missing_and_sends_nothing() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]));
        let request = SendAwaitingLinkAlertRequest {
            missing_product: None,
            ..request(ana.user_id)
        };
        let entry = request.inbox;

        let result = setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "missing",
                ..
            }))
        ));
        assert!(setup.gateway.sent().is_empty());
        assert!(!setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn the_audit_and_the_deliveries_keep_no_name_or_text() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]));

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(ana.user_id))
            .await
            .unwrap();

        let audit = format!("{:?}", setup.repository.actions());
        assert!(!audit.contains("João"), "{audit}");
        assert!(!audit.contains("SOJA01"), "{audit}");
    }
}
