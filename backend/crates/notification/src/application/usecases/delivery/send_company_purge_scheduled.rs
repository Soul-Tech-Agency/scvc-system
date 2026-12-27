use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Outgoing, deliver, name_among_owners_or_members, require_system};
use crate::application::gateways::message_gateway::MessageGateway;
use crate::application::ports::recipient_directory::RecipientDirectory;
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::content::Content;

pub struct SendCompanyPurgeScheduledRequest {
    pub company_name: String,
    pub requested_by: Uuid,
    pub purge_at: DateTime<Utc>,
    pub inbox: InboxEntry,
}

pub struct SendCompanyPurgeScheduledResponse {
    pub data: Vec<Delivery>,
}

pub struct SendCompanyPurgeScheduledUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
    recipient_directory: Arc<dyn RecipientDirectory>,
    message_gateway: Arc<dyn MessageGateway>,
    app_name: String,
}

impl SendCompanyPurgeScheduledUseCase {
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
        request: SendCompanyPurgeScheduledRequest,
    ) -> Result<SendCompanyPurgeScheduledResponse, UseCaseError> {
        require_system(actor)?;
        if self
            .delivery_repository
            .inbox_contains(&request.inbox)
            .await?
        {
            return Ok(SendCompanyPurgeScheduledResponse { data: Vec::new() });
        }

        let owners = self.recipient_directory.owners(actor.company_id()).await?;
        let mut outgoing = Vec::new();
        if !owners.is_empty() {
            let content = Content::CompanyPurgeScheduled {
                company_name: request.company_name,
                requester_name: name_among_owners_or_members(
                    self.recipient_directory.as_ref(),
                    actor.company_id(),
                    &owners,
                    request.requested_by,
                )
                .await?,
                purge_at: request.purge_at,
            };
            outgoing.extend(
                owners
                    .iter()
                    .flat_map(|owner| Outgoing::by_email_and_whatsapp(owner, content.clone())),
            );
        }

        let deliveries = deliver(
            actor,
            self.delivery_repository.as_ref(),
            self.message_gateway.as_ref(),
            &self.app_name,
            &request.inbox,
            outgoing,
        )
        .await?;

        Ok(SendCompanyPurgeScheduledResponse { data: deliveries })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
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
        usecase: SendCompanyPurgeScheduledUseCase,
    }

    fn setup(directory: FakeRecipientDirectory) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase = SendCompanyPurgeScheduledUseCase::new(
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

    fn request(requested_by: Uuid) -> SendCompanyPurgeScheduledRequest {
        SendCompanyPurgeScheduledRequest {
            company_name: "Fazenda Santa Rita".to_string(),
            requested_by,
            purge_at: Utc.with_ymd_and_hms(2026, 10, 16, 1, 5, 0).unwrap(),
            inbox: inbox("notification.CompanyPurgeScheduled"),
        }
    }

    #[tokio::test]
    async fn tells_every_owner_by_email_and_whatsapp_who_asked_and_when() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(FakeRecipientDirectory::default().with_members(
            company_id,
            vec![owner(&ana), owner(&bruno), member(&carla())],
        ));

        let deliveries = setup
            .usecase
            .handle(&Actor::system(None, company_id), request(ana.user_id))
            .await
            .unwrap()
            .data;

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 4);
        assert_eq!(sent[2].channel, Channel::Email);
        assert_eq!(sent[2].destination, "bruno@example.com");
        assert_eq!(
            sent[2].subject.as_deref(),
            Some("A companhia Fazenda Santa Rita será apagada em 15/10/2026")
        );
        assert_eq!(
            sent[2].body,
            "Ana pediu para apagar a companhia Fazenda Santa Rita do Safra. Ela será apagada em 15/10/2026 às 22:05. Até lá, qualquer dono pode cancelar o pedido no Safra. Depois, os dados serão exportados para quem pediu e apagados."
        );
        assert!(
            deliveries
                .iter()
                .all(|delivery| delivery.template() == Template::CompanyPurgeScheduled)
        );
    }

    #[tokio::test]
    async fn the_requester_name_may_come_from_a_member_who_is_not_an_owner() {
        let company_id = Uuid::now_v7();
        let carla = carla();
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana()), member(&carla)]),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(carla.user_id))
            .await
            .unwrap();

        assert!(setup.gateway.sent()[0].body.starts_with("Carla pediu"));
    }

    #[tokio::test]
    async fn a_requester_missing_from_the_members_is_named_as_a_user() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));
        let request = request(Uuid::now_v7());
        let entry = request.inbox;

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 2);
        assert!(
            sent[0]
                .body
                .starts_with("Um usuário da empresa pediu para apagar a companhia")
        );
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn the_owners_of_a_removed_company_are_told_with_the_requester_name_from_the_owners() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_owners(company_id, vec![ana.clone(), bruno.clone()]),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(ana.user_id))
            .await
            .unwrap();

        let destinations: Vec<String> = setup
            .gateway
            .sent()
            .iter()
            .map(|message| message.destination.clone())
            .collect();
        assert_eq!(
            destinations,
            [
                "ana@example.com",
                "+5514999999999",
                "bruno@example.com",
                "+5514988888888"
            ]
        );
        assert!(setup.gateway.sent()[2].body.starts_with("Ana pediu"));
    }

    #[tokio::test]
    async fn a_company_without_owners_records_only_the_inbox_entry() {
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
    async fn the_owners_of_another_company_are_not_told() {
        let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
        let ana = ana();
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![member(&ana)])
                .with_members(other_company, vec![owner(&ana), owner(&bruno())]),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(ana.user_id))
            .await
            .unwrap();

        assert!(setup.gateway.sent().is_empty());
    }

    #[tokio::test]
    async fn an_event_already_in_the_inbox_sends_nothing() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]));
        let first = request(ana.user_id);
        let again = SendCompanyPurgeScheduledRequest {
            inbox: first.inbox,
            ..request(ana.user_id)
        };
        let actor = Actor::system(None, company_id);
        setup.usecase.handle(&actor, first).await.unwrap();

        setup.usecase.handle(&actor, again).await.unwrap();

        assert_eq!(setup.gateway.sent().len(), 2);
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
}
