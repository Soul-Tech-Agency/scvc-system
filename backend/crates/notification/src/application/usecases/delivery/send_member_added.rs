use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Outgoing, deliver, require_system};
use crate::application::gateways::message_gateway::MessageGateway;
use crate::application::ports::recipient_directory::{Recipient, RecipientDirectory};
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::content::{Content, LoginWith};

pub struct SendMemberAddedRequest {
    pub user_id: Uuid,
    pub company_name: String,
    pub inbox: InboxEntry,
}

pub struct SendMemberAddedResponse {
    pub data: Vec<Delivery>,
}

pub struct SendMemberAddedUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
    recipient_directory: Arc<dyn RecipientDirectory>,
    message_gateway: Arc<dyn MessageGateway>,
    app_name: String,
    app_url: Option<String>,
}

fn login_with(recipient: &Recipient) -> LoginWith {
    match (
        recipient.usable_email().is_some(),
        recipient.usable_phone().is_some(),
    ) {
        (true, false) => LoginWith::Email,
        (false, _) => LoginWith::Phone,
        (true, true) => LoginWith::EmailOrPhone,
    }
}

impl SendMemberAddedUseCase {
    pub fn new(
        delivery_repository: Arc<dyn DeliveryRepository>,
        recipient_directory: Arc<dyn RecipientDirectory>,
        message_gateway: Arc<dyn MessageGateway>,
        app_name: String,
        app_url: Option<String>,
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
        request: SendMemberAddedRequest,
    ) -> Result<SendMemberAddedResponse, UseCaseError> {
        require_system(actor)?;
        if self
            .delivery_repository
            .inbox_contains(&request.inbox)
            .await?
        {
            return Ok(SendMemberAddedResponse { data: Vec::new() });
        }

        let members = self.recipient_directory.members(actor.company_id()).await?;
        let outgoing = members
            .iter()
            .filter(|member| member.recipient.user_id == request.user_id)
            .flat_map(|member| {
                let recipient = &member.recipient;
                let content = Content::MemberAdded {
                    company_name: request.company_name.clone(),
                    login_with: login_with(recipient),
                    app_url: self.app_url.clone(),
                };
                Outgoing::by_email_and_whatsapp(recipient, content)
            })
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

        Ok(SendMemberAddedResponse { data: deliveries })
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

    struct Setup {
        repository: Arc<FakeDeliveryRepository>,
        gateway: Arc<FakeMessageGateway>,
        usecase: SendMemberAddedUseCase,
    }

    fn setup(directory: FakeRecipientDirectory) -> Setup {
        setup_at(directory, None)
    }

    fn setup_at(directory: FakeRecipientDirectory, app_url: Option<String>) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase = SendMemberAddedUseCase::new(
            repository.clone(),
            Arc::new(directory),
            gateway.clone(),
            APP_NAME.to_string(),
            app_url,
        );
        Setup {
            repository,
            gateway,
            usecase,
        }
    }

    fn request(user_id: Uuid) -> SendMemberAddedRequest {
        SendMemberAddedRequest {
            user_id,
            company_name: "Cerealista Boa Safra".to_string(),
            inbox: inbox("notification.MemberAdded"),
        }
    }

    #[tokio::test]
    async fn tells_the_added_member_by_email_and_whatsapp() {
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
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].channel, Channel::Email);
        assert_eq!(sent[0].destination, "ana@example.com");
        assert_eq!(
            sent[0].subject.as_deref(),
            Some("Você foi adicionado à companhia Cerealista Boa Safra")
        );
        let body = "Você foi adicionado à companhia Cerealista Boa Safra no Safra. Para acessar, entre com o seu e-mail ou telefone.";
        assert_eq!(sent[0].body, body);
        assert_eq!(sent[1].channel, Channel::WhatsApp);
        assert_eq!(sent[1].destination, "+5514999999999");
        assert_eq!(sent[1].body, body);
    }

    #[tokio::test]
    async fn the_message_ends_with_the_address_of_the_system_when_it_is_configured() {
        let company_id = Uuid::now_v7();
        let mut ana = ana();
        ana.email = None;
        let setup = setup_at(
            FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]),
            Some("https://app.example.com".to_string()),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(ana.user_id))
            .await
            .unwrap();

        assert_eq!(
            setup.gateway.sent()[0].body,
            "Você foi adicionado à companhia Cerealista Boa Safra no Safra. Para acessar, entre com o seu telefone em https://app.example.com."
        );
    }

    #[tokio::test]
    async fn ac6_a_member_without_email_is_told_by_whatsapp_only() {
        let company_id = Uuid::now_v7();
        let mut ana = ana();
        ana.email = None;
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]));
        let request = request(ana.user_id);
        let entry = request.inbox;

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert_eq!(sent[0].destination, "+5514999999999");
        assert_eq!(
            sent[0].body,
            "Você foi adicionado à companhia Cerealista Boa Safra no Safra. Para acessar, entre com o seu telefone."
        );
        assert_eq!(setup.repository.all().len(), 1);
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn ac26_a_member_with_an_unproven_email_is_told_by_whatsapp_only_to_enter_with_the_phone()
    {
        let company_id = Uuid::now_v7();
        let mut ana = ana();
        ana.email_proven = false;
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]));

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(ana.user_id))
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::WhatsApp);
        assert!(
            sent[0]
                .body
                .ends_with("Para acessar, entre com o seu telefone.")
        );
    }

    #[tokio::test]
    async fn ac32_a_member_with_an_unproven_phone_is_told_by_email_only_to_enter_with_the_email() {
        let company_id = Uuid::now_v7();
        let mut ana = ana();
        ana.phone_proven = false;
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]));
        let request = request(ana.user_id);
        let entry = request.inbox;

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].channel, Channel::Email);
        assert_eq!(sent[0].destination, "ana@example.com");
        assert!(
            sent[0]
                .body
                .ends_with("Para acessar, entre com o seu e-mail.")
        );
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn each_message_is_a_delivery_audited_with_the_member_as_subject() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]));
        let request = request(ana.user_id);
        let entry = request.inbox;

        let deliveries = setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await
            .unwrap()
            .data;

        assert_eq!(deliveries.len(), 2);
        assert_eq!(setup.repository.all(), deliveries);
        assert!(deliveries.iter().all(|delivery| {
            delivery.template() == Template::MemberAdded
                && delivery.user_id() == ana.user_id
                && delivery.event_id() == entry.event_id
        }));
        for action in setup.repository.actions() {
            assert_eq!(action.action, "notification.delivery.register");
            assert_eq!(action.company_id, Some(company_id));
            assert_eq!(action.subject_ids, [ana.user_id]);
        }
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn sends_nothing_when_the_member_was_removed_before_the_message_went_out() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup = setup(
            FakeRecipientDirectory::default().with_members(company_id, vec![owner(&bruno())]),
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
        assert!(setup.repository.actions().is_empty());
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn sends_nothing_when_the_company_was_removed() {
        let setup = setup(FakeRecipientDirectory::default());

        setup
            .usecase
            .handle(&Actor::system(None, Uuid::now_v7()), request(ana().user_id))
            .await
            .unwrap();

        assert!(setup.gateway.sent().is_empty());
    }

    #[tokio::test]
    async fn looks_for_the_member_only_in_the_company_of_the_event() {
        let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
        let ana = ana();
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&bruno())])
                .with_members(other_company, vec![member(&ana)]),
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
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]));
        let first = request(ana.user_id);
        let again = SendMemberAddedRequest {
            inbox: first.inbox,
            ..request(ana.user_id)
        };
        let actor = Actor::system(None, company_id);
        setup.usecase.handle(&actor, first).await.unwrap();

        let response = setup.usecase.handle(&actor, again).await.unwrap();

        assert!(response.data.is_empty());
        assert_eq!(setup.gateway.sent().len(), 2);
    }

    #[tokio::test]
    async fn only_the_system_sends_it() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana)]));

        assert!(matches!(
            setup
                .usecase
                .handle(&user_actor(company_id), request(ana.user_id))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert!(setup.gateway.sent().is_empty());
    }
}
