use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Outgoing, deliver, name_among_owners_or_members, require_system};
use crate::application::gateways::message_gateway::MessageGateway;
use crate::application::ports::recipient_directory::RecipientDirectory;
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::content::Content;

pub struct SendCompanyPurgeCanceledRequest {
    pub company_name: String,
    pub canceled_by: Option<Uuid>,
    pub inbox: InboxEntry,
}

pub struct SendCompanyPurgeCanceledResponse {
    pub data: Vec<Delivery>,
}

pub struct SendCompanyPurgeCanceledUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
    recipient_directory: Arc<dyn RecipientDirectory>,
    message_gateway: Arc<dyn MessageGateway>,
    app_name: String,
}

impl SendCompanyPurgeCanceledUseCase {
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
        request: SendCompanyPurgeCanceledRequest,
    ) -> Result<SendCompanyPurgeCanceledResponse, UseCaseError> {
        require_system(actor)?;
        if self
            .delivery_repository
            .inbox_contains(&request.inbox)
            .await?
        {
            return Ok(SendCompanyPurgeCanceledResponse { data: Vec::new() });
        }

        let owners = self.recipient_directory.owners(actor.company_id()).await?;
        let mut outgoing = Vec::new();
        if !owners.is_empty() {
            let canceled_by_name = match request.canceled_by {
                Some(user_id) => Some(
                    name_among_owners_or_members(
                        self.recipient_directory.as_ref(),
                        actor.company_id(),
                        &owners,
                        user_id,
                    )
                    .await?,
                ),
                None => None,
            };
            let content = Content::CompanyPurgeCanceled {
                company_name: request.company_name,
                canceled_by_name,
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

        Ok(SendCompanyPurgeCanceledResponse { data: deliveries })
    }
}

#[cfg(test)]
mod tests {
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
        usecase: SendCompanyPurgeCanceledUseCase,
    }

    fn setup(directory: FakeRecipientDirectory) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase = SendCompanyPurgeCanceledUseCase::new(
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

    fn request(canceled_by: Option<Uuid>) -> SendCompanyPurgeCanceledRequest {
        SendCompanyPurgeCanceledRequest {
            company_name: "Fazenda Santa Rita".to_string(),
            canceled_by,
            inbox: inbox("notification.CompanyPurgeCanceled"),
        }
    }

    #[tokio::test]
    async fn tells_every_owner_who_canceled() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(FakeRecipientDirectory::default().with_members(
            company_id,
            vec![owner(&ana), member(&carla()), owner(&bruno)],
        ));

        let deliveries = setup
            .usecase
            .handle(
                &Actor::system(None, company_id),
                request(Some(bruno.user_id)),
            )
            .await
            .unwrap()
            .data;

        let sent = setup.gateway.sent();
        let destinations: Vec<&str> = sent
            .iter()
            .map(|message| message.destination.as_str())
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
        assert_eq!(
            sent[0].subject.as_deref(),
            Some("Pedido para apagar a companhia Fazenda Santa Rita cancelado")
        );
        assert_eq!(
            sent[0].body,
            "Bruno cancelou o pedido para apagar a companhia Fazenda Santa Rita. Nada foi apagado."
        );
        assert!(
            deliveries
                .iter()
                .all(|delivery| delivery.template() == Template::CompanyPurgeCanceled)
        );
    }

    #[tokio::test]
    async fn without_who_canceled_says_the_requester_is_no_longer_an_owner() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(None))
            .await
            .unwrap();

        assert_eq!(
            setup.gateway.sent()[1].body,
            "O pedido para apagar a companhia Fazenda Santa Rita foi cancelado, porque quem pediu não é mais dono dela. Nada foi apagado."
        );
    }

    #[tokio::test]
    async fn who_canceled_missing_from_the_members_is_named_as_a_user() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));

        let request = request(Some(Uuid::now_v7()));
        let entry = request.inbox;

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 2);
        assert_eq!(
            sent[0].body,
            "Um usuário da empresa cancelou o pedido para apagar a companhia Fazenda Santa Rita. Nada foi apagado."
        );
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn the_owners_of_a_removed_company_are_told_with_the_name_of_who_canceled() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_owners(company_id, vec![ana.clone(), bruno.clone()]),
        );

        setup
            .usecase
            .handle(
                &Actor::system(None, company_id),
                request(Some(bruno.user_id)),
            )
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 4);
        assert_eq!(sent[0].destination, "ana@example.com");
        assert_eq!(sent[2].destination, "bruno@example.com");
        assert_eq!(
            sent[0].body,
            "Bruno cancelou o pedido para apagar a companhia Fazenda Santa Rita. Nada foi apagado."
        );
    }

    #[tokio::test]
    async fn who_canceled_may_be_named_from_a_member_who_is_not_an_owner() {
        let company_id = Uuid::now_v7();
        let carla = carla();
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana()), member(&carla)]),
        );

        setup
            .usecase
            .handle(
                &Actor::system(None, company_id),
                request(Some(carla.user_id)),
            )
            .await
            .unwrap();

        assert!(setup.gateway.sent()[0].body.starts_with("Carla cancelou"));
    }

    #[tokio::test]
    async fn a_company_without_owners_records_only_the_inbox_entry() {
        let setup = setup(FakeRecipientDirectory::default());
        let request = request(Some(Uuid::now_v7()));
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
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![member(&ana())])
                .with_members(other_company, vec![owner(&bruno())]),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(None))
            .await
            .unwrap();

        assert!(setup.gateway.sent().is_empty());
    }

    #[tokio::test]
    async fn an_event_already_in_the_inbox_sends_nothing() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));
        let first = request(None);
        let again = SendCompanyPurgeCanceledRequest {
            inbox: first.inbox,
            ..request(None)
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
                .handle(&user_actor(company_id), request(None))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
