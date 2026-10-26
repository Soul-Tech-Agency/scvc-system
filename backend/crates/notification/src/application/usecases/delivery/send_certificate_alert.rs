use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};

use super::{Outgoing, deliver, owners, require_system};
use crate::application::gateways::message_gateway::MessageGateway;
use crate::application::ports::recipient_directory::RecipientDirectory;
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::content::Content;

pub struct SendCertificateAlertRequest {
    pub company_name: String,
    pub expires_at: DateTime<Utc>,
    pub days_left: i64,
    pub inbox: InboxEntry,
}

pub struct SendCertificateAlertResponse {
    pub data: Vec<Delivery>,
}

pub struct SendCertificateAlertUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
    recipient_directory: Arc<dyn RecipientDirectory>,
    message_gateway: Arc<dyn MessageGateway>,
    app_name: String,
}

impl SendCertificateAlertUseCase {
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
        request: SendCertificateAlertRequest,
    ) -> Result<SendCertificateAlertResponse, UseCaseError> {
        require_system(actor)?;
        if self
            .delivery_repository
            .inbox_contains(&request.inbox)
            .await?
        {
            return Ok(SendCertificateAlertResponse { data: Vec::new() });
        }

        let members = self.recipient_directory.members(actor.company_id()).await?;
        let content = Content::CertificateExpiring {
            company_name: request.company_name,
            days_left: request.days_left,
            expires_at: request.expires_at,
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

        Ok(SendCertificateAlertResponse { data: deliveries })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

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
        usecase: SendCertificateAlertUseCase,
    }

    fn setup(directory: FakeRecipientDirectory) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase = SendCertificateAlertUseCase::new(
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

    fn request(days_left: i64) -> SendCertificateAlertRequest {
        SendCertificateAlertRequest {
            company_name: "Cerealista Boa Safra".to_string(),
            expires_at: Utc.with_ymd_and_hms(2026, 11, 13, 15, 0, 0).unwrap(),
            days_left,
            inbox: inbox("notification.CertificateExpiryDetected"),
        }
    }

    #[tokio::test]
    async fn warns_each_owner_by_email_and_whatsapp() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(FakeRecipientDirectory::default().with_members(
            company_id,
            vec![owner(&ana), member(&carla()), owner(&bruno)],
        ));

        let deliveries = setup
            .usecase
            .handle(&Actor::system(None, company_id), request(7))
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
                .all(|delivery| delivery.template() == Template::CertificateExpiring)
        );
    }

    #[tokio::test]
    async fn ac8_an_owner_without_email_is_warned_by_whatsapp_only_and_the_event_is_done() {
        let company_id = Uuid::now_v7();
        let mut ana = ana();
        ana.email = None;
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana), owner(&bruno())]),
        );
        let request = request(7);
        let entry = request.inbox;

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await
            .unwrap();

        let sent: Vec<(Channel, String)> = setup
            .gateway
            .sent()
            .into_iter()
            .map(|message| (message.channel, message.destination))
            .collect();
        assert_eq!(
            sent,
            [
                (Channel::WhatsApp, "+5514999999999".to_string()),
                (Channel::Email, "bruno@example.com".to_string()),
                (Channel::WhatsApp, "+5514988888888".to_string()),
            ]
        );
        assert_eq!(setup.repository.all().len(), 3);
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn the_warning_says_when_the_certificate_expires() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(1))
            .await
            .unwrap();

        let email = &setup.gateway.sent()[0];
        assert_eq!(
            email.subject.as_deref(),
            Some("Certificado digital vence amanhã")
        );
        assert_eq!(
            email.body,
            "O certificado digital A1 da companhia Cerealista Boa Safra vence amanhã (13/11/2026). Sem um certificado válido, não é possível emitir notas fiscais. Envie o novo certificado no Safra."
        );
    }

    #[tokio::test]
    async fn a_company_without_members_records_only_the_inbox_entry() {
        let setup = setup(FakeRecipientDirectory::default());
        let request = request(30);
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
    async fn the_owners_of_another_company_are_not_warned() {
        let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![member(&ana())])
                .with_members(other_company, vec![owner(&bruno())]),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(15))
            .await
            .unwrap();

        assert!(setup.gateway.sent().is_empty());
    }

    #[tokio::test]
    async fn an_event_already_in_the_inbox_sends_nothing() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));
        let first = request(0);
        let again = SendCertificateAlertRequest {
            inbox: first.inbox,
            ..request(0)
        };
        let actor = Actor::system(None, company_id);
        setup.usecase.handle(&actor, first).await.unwrap();

        setup.usecase.handle(&actor, again).await.unwrap();

        assert_eq!(setup.gateway.sent().len(), 2);
    }

    #[tokio::test]
    async fn only_the_system_sends_it() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));

        assert!(matches!(
            setup
                .usecase
                .handle(&user_actor(company_id), request(7))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }

    #[tokio::test]
    async fn rejects_a_warning_for_a_certificate_that_already_expired_and_sends_nothing() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));
        let request = request(-1);
        let entry = request.inbox;

        let result = setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "days_left",
                ..
            }))
        ));
        assert!(setup.gateway.sent().is_empty());
        assert!(setup.repository.all().is_empty());
        assert!(!setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn the_warning_of_the_day_it_expires_says_today() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(0))
            .await
            .unwrap();

        assert_eq!(
            setup.gateway.sent()[0].subject.as_deref(),
            Some("Certificado digital vence hoje")
        );
    }

    #[tokio::test]
    async fn a_company_with_only_restricted_members_records_only_the_inbox_entry() {
        let company_id = Uuid::now_v7();
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![member(&ana()), member(&bruno())]),
        );
        let request = request(7);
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
    async fn every_warning_is_audited_with_its_owner_as_subject() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana), owner(&bruno)]),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(7))
            .await
            .unwrap();

        let actions = setup.repository.actions();
        assert_eq!(actions.len(), 4);
        let subjects: Vec<Uuid> = actions
            .iter()
            .flat_map(|action| action.subject_ids.clone())
            .collect();
        assert_eq!(
            subjects,
            [ana.user_id, ana.user_id, bruno.user_id, bruno.user_id]
        );
        assert!(
            actions
                .iter()
                .all(|action| action.action == "notification.delivery.register"
                    && action.company_id == Some(company_id)
                    && action.personal_fields == ["/destination"])
        );
    }
}
