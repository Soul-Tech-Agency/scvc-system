use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Outgoing, changed_by_name, deliver, owners, require_system};
use crate::application::gateways::message_gateway::MessageGateway;
use crate::application::ports::recipient_directory::RecipientDirectory;
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::content::Content;

pub struct SendWithholdingTaxPaymentChangedRequest {
    pub tax_name: String,
    pub previous_payee_name: Option<String>,
    pub payee_name: Option<String>,
    pub previous_due_day: i16,
    pub due_day: i16,
    pub changed_by: Option<Uuid>,
    pub previous_due_day_adjustment: Option<String>,
    pub due_day_adjustment: Option<String>,
    pub inbox: InboxEntry,
}

pub struct SendWithholdingTaxPaymentChangedResponse {
    pub data: Vec<Delivery>,
}

pub struct SendWithholdingTaxPaymentChangedUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
    recipient_directory: Arc<dyn RecipientDirectory>,
    message_gateway: Arc<dyn MessageGateway>,
    app_name: String,
}

impl SendWithholdingTaxPaymentChangedUseCase {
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
        request: SendWithholdingTaxPaymentChangedRequest,
    ) -> Result<SendWithholdingTaxPaymentChangedResponse, UseCaseError> {
        require_system(actor)?;
        if self
            .delivery_repository
            .inbox_contains(&request.inbox)
            .await?
        {
            return Ok(SendWithholdingTaxPaymentChangedResponse { data: Vec::new() });
        }

        let members = self.recipient_directory.members(actor.company_id()).await?;
        let company_name = self
            .recipient_directory
            .company_name(actor.company_id())
            .await?;
        let content = Content::WithholdingTaxPaymentChanged {
            company_name,
            tax_name: request.tax_name,
            changed_by_name: changed_by_name(&members, request.changed_by),
            previous_payee_name: request.previous_payee_name,
            payee_name: request.payee_name,
            previous_due_day: request.previous_due_day,
            due_day: request.due_day,
            previous_due_day_adjustment: request.previous_due_day_adjustment,
            due_day_adjustment: request.due_day_adjustment,
        };
        let outgoing = owners(&members)
            .flat_map(|owner| Outgoing::by_email_and_whatsapp(owner, content.clone()))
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

        Ok(SendWithholdingTaxPaymentChangedResponse { data: deliveries })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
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
        usecase: SendWithholdingTaxPaymentChangedUseCase,
    }

    fn setup(directory: FakeRecipientDirectory) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase = SendWithholdingTaxPaymentChangedUseCase::new(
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

    fn request(changed_by: Option<Uuid>) -> SendWithholdingTaxPaymentChangedRequest {
        SendWithholdingTaxPaymentChangedRequest {
            tax_name: "Funrural".to_string(),
            previous_payee_name: Some("Receita Federal".to_string()),
            payee_name: Some("Posto Estrada".to_string()),
            previous_due_day: 20,
            due_day: 25,
            changed_by,
            previous_due_day_adjustment: None,
            due_day_adjustment: None,
            inbox: inbox("notification.WithholdingTaxPaymentChanged"),
        }
    }

    #[tokio::test]
    async fn tells_each_owner_by_email_and_whatsapp() {
        let company_id = Uuid::now_v7();
        let (ana, bruno, carla) = (ana(), bruno(), carla());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana), member(&carla), owner(&bruno)]),
        );

        let deliveries = setup
            .usecase
            .handle(
                &Actor::system(None, company_id),
                request(Some(carla.user_id)),
            )
            .await
            .unwrap()
            .data;

        let sent: Vec<(Channel, String)> = setup
            .gateway
            .sent()
            .into_iter()
            .map(|message| (message.channel, message.destination))
            .collect();
        assert_eq!(
            sent,
            [
                (Channel::Email, "ana@example.com".to_string()),
                (Channel::WhatsApp, "+5514999999999".to_string()),
                (Channel::Email, "bruno@example.com".to_string()),
                (Channel::WhatsApp, "+5514988888888".to_string()),
            ]
        );
        assert!(
            deliveries
                .iter()
                .all(|delivery| delivery.template() == Template::WithholdingTaxPaymentChanged)
        );
    }

    #[tokio::test]
    async fn the_notice_says_who_changed_it_the_tax_the_company_the_payees_and_the_days() {
        let company_id = Uuid::now_v7();
        let (ana, carla) = (ana(), carla());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana), member(&carla)])
                .with_company_name(company_id, "Cerealista Boa Safra"),
        );

        setup
            .usecase
            .handle(
                &Actor::system(None, company_id),
                request(Some(carla.user_id)),
            )
            .await
            .unwrap();

        let email = &setup.gateway.sent()[0];
        assert_eq!(
            email.subject.as_deref(),
            Some("Pagamento do imposto Funrural alterado")
        );
        assert_eq!(
            email.body,
            "Carla alterou o pagamento do imposto Funrural na companhia Cerealista Boa Safra. Antes, ele era pago a Receita Federal, com vencimento no dia 20. Agora, é pago a Posto Estrada, com vencimento no dia 25. Se você não reconhece essa alteração, confira no Safra antes de pagar esse imposto."
        );
    }

    #[tokio::test]
    async fn a_change_without_a_user_is_said_to_come_from_an_integration() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(None))
            .await
            .unwrap();

        assert!(
            setup.gateway.sent()[0]
                .body
                .starts_with("Uma integração alterou o pagamento do imposto Funrural.")
        );
    }

    #[tokio::test]
    async fn a_change_by_someone_no_longer_a_member_is_said_to_come_from_a_member() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));

        setup
            .usecase
            .handle(
                &Actor::system(None, company_id),
                request(Some(Uuid::now_v7())),
            )
            .await
            .unwrap();

        assert!(
            setup.gateway.sent()[0]
                .body
                .starts_with("Um membro alterou")
        );
    }

    #[tokio::test]
    async fn the_owners_of_another_company_are_not_told() {
        let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![member(&ana())])
                .with_members(other_company, vec![owner(&bruno())]),
        );
        let request = request(None);
        let entry = request.inbox;

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await
            .unwrap();

        assert!(setup.gateway.sent().is_empty());
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn an_event_already_in_the_inbox_sends_nothing() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));
        let first = request(None);
        let again = SendWithholdingTaxPaymentChangedRequest {
            inbox: first.inbox,
            ..request(None)
        };
        let actor = Actor::system(None, company_id);
        setup.usecase.handle(&actor, first).await.unwrap();

        let second = setup.usecase.handle(&actor, again).await.unwrap();

        assert!(second.data.is_empty());
        assert_eq!(setup.gateway.sent().len(), 2);
        assert_eq!(setup.repository.all().len(), 2);
    }

    #[tokio::test]
    async fn the_audit_record_holds_the_template_and_never_the_notice_text() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]));

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(Some(ana.user_id)))
            .await
            .unwrap();

        let actions = setup.repository.actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(
            actions[0].after.as_ref().unwrap()["template"],
            "withholding_tax_payment_changed"
        );
        for action in &actions {
            assert_eq!(action.subject_ids, [ana.user_id]);
            let stored = serde_json::to_string(action).unwrap();
            for text in ["Funrural", "Receita Federal", "Posto Estrada"] {
                assert!(!stored.contains(text), "{stored}");
            }
        }
    }

    #[tokio::test]
    async fn rejects_a_due_day_outside_1_to_31_and_sends_nothing() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));
        let request = SendWithholdingTaxPaymentChangedRequest {
            due_day: 32,
            ..request(None)
        };
        let entry = request.inbox;

        let result = setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "due_day",
                ..
            }))
        ));
        assert!(setup.gateway.sent().is_empty());
        assert!(!setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn only_the_system_sends_it() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));

        assert!(matches!(
            setup
                .usecase
                .handle(&user_actor(company_id), request(None))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert!(setup.gateway.sent().is_empty());
    }
}
