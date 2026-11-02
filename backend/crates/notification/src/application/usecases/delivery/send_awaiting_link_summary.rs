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
    MissingProduct, SummaryReason, links_url,
};
use crate::enterprise::value_objects::delivery::content::Content;

pub struct SendAwaitingLinkSummaryRequest {
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub reason: SummaryReason,
    pub ticket_count: i64,
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub product_codes: Vec<MissingProduct>,
    pub product_code_count: i64,
    pub producer_code_count: i64,
    pub ceiling_window_start: Option<DateTime<Utc>>,
    pub inbox: InboxEntry,
}

pub struct SendAwaitingLinkSummaryResponse {
    pub data: Vec<Delivery>,
}

pub struct SendAwaitingLinkSummaryUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
    recipient_directory: Arc<dyn RecipientDirectory>,
    message_gateway: Arc<dyn MessageGateway>,
    app_name: String,
    app_url: String,
}

impl SendAwaitingLinkSummaryUseCase {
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
        request: SendAwaitingLinkSummaryRequest,
    ) -> Result<SendAwaitingLinkSummaryResponse, UseCaseError> {
        require_system(actor)?;
        if self
            .delivery_repository
            .inbox_contains(&request.inbox)
            .await?
        {
            return Ok(SendAwaitingLinkSummaryResponse { data: Vec::new() });
        }

        let members = self.recipient_directory.members(actor.company_id()).await?;
        let content = Content::TicketsAwaitingLinkSummary {
            scale_name: request.scale_name,
            reason: request.reason,
            ticket_count: request.ticket_count,
            from: request.from,
            to: request.to,
            product_codes: request.product_codes,
            product_code_count: request.product_code_count,
            producer_code_count: request.producer_code_count,
            ceiling_window_start: request.ceiling_window_start,
            sent_at: Utc::now(),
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

        Ok(SendAwaitingLinkSummaryResponse { data: deliveries })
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
        usecase: SendAwaitingLinkSummaryUseCase,
    }

    fn setup(directory: FakeRecipientDirectory) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase = SendAwaitingLinkSummaryUseCase::new(
            repository.clone(),
            Arc::new(directory),
            gateway.clone(),
            APP_NAME.to_string(),
            "https://app.example.com/".to_string(),
        );
        Setup {
            repository,
            gateway,
            usecase,
        }
    }

    fn request(responsible_user_id: Uuid) -> SendAwaitingLinkSummaryRequest {
        SendAwaitingLinkSummaryRequest {
            scale_id: Uuid::nil(),
            scale_name: "Entrada".to_string(),
            responsible_user_id,
            reason: SummaryReason::CatchUp,
            ticket_count: 30,
            from: "2026-10-28T13:00:00Z".parse().unwrap(),
            to: "2026-10-30T15:00:00Z".parse().unwrap(),
            product_codes: vec![MissingProduct {
                code: "SOJA01".to_string(),
                name: Some("Soja".to_string()),
            }],
            product_code_count: 1,
            producer_code_count: 4,
            ceiling_window_start: None,
            inbox: inbox("notification.TicketsAwaitingLinkSummarized"),
        }
    }

    #[tokio::test]
    async fn tells_the_scale_responsible_by_whatsapp_with_counts_and_link() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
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
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(sent[0].destination, "+5514999999999");
        assert_eq!(sent[0].template, Template::TicketsAwaitingLinkSummary);
        assert_eq!(
            sent[0].body,
            "Balança Entrada: 30 tickets enviados entre 28/10/2026 e 30/10/2026 aguardam vínculo. Faltam 1 código de produto: Soja (SOJA01) e 4 códigos de produtor. Vincule em: https://app.example.com/balanca/tickets?situacao=awaiting_links&balanca=00000000-0000-0000-0000-000000000000&periodo=todos"
        );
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
        let again = SendAwaitingLinkSummaryRequest {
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
    async fn rejects_a_summary_without_tickets_and_sends_nothing() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]));
        let request = SendAwaitingLinkSummaryRequest {
            ticket_count: 0,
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
                field: "ticket_count",
                ..
            }))
        ));
        assert!(setup.gateway.sent().is_empty());
        assert!(!setup.repository.inbox_has(&entry));
    }
}
