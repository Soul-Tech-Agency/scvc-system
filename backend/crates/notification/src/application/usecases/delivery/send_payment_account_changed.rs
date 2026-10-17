use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Outgoing, deliver, owners, require_system};
use crate::application::gateways::message_gateway::MessageGateway;
use crate::application::ports::recipient_directory::{MemberRecipient, RecipientDirectory};
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::account_change::AccountChange;
use crate::enterprise::value_objects::delivery::content::Content;
use crate::enterprise::value_objects::delivery::payment_method::PaymentMethod;

const AN_INTEGRATION: &str = "Uma integração";
const A_MEMBER: &str = "Um membro";

pub struct SendPaymentAccountChangedRequest {
    pub company_name: String,
    pub partner_name: String,
    pub method: String,
    pub change: String,
    pub primary: bool,
    pub changed_by: Option<Uuid>,
    pub inbox: InboxEntry,
}

pub struct SendPaymentAccountChangedResponse {
    pub data: Vec<Delivery>,
}

pub struct SendPaymentAccountChangedUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
    recipient_directory: Arc<dyn RecipientDirectory>,
    message_gateway: Arc<dyn MessageGateway>,
    app_name: String,
}

impl SendPaymentAccountChangedUseCase {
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
        request: SendPaymentAccountChangedRequest,
    ) -> Result<SendPaymentAccountChangedResponse, UseCaseError> {
        require_system(actor)?;
        if self
            .delivery_repository
            .inbox_contains(&request.inbox)
            .await?
        {
            return Ok(SendPaymentAccountChangedResponse { data: Vec::new() });
        }

        let method: PaymentMethod = request.method.parse()?;
        let change: AccountChange = request.change.parse()?;
        let members = self.recipient_directory.members(actor.company_id()).await?;
        let content = Content::PaymentAccountChanged {
            company_name: request.company_name,
            partner_name: request.partner_name,
            changed_by_name: changed_by_name(&members, request.changed_by),
            method,
            change,
            primary: request.primary,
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

        Ok(SendPaymentAccountChangedResponse { data: deliveries })
    }
}

fn changed_by_name(members: &[MemberRecipient], changed_by: Option<Uuid>) -> String {
    let Some(user_id) = changed_by else {
        return AN_INTEGRATION.to_string();
    };
    members
        .iter()
        .find(|member| member.recipient.user_id == user_id)
        .map_or_else(
            || A_MEMBER.to_string(),
            |member| member.recipient.name.clone(),
        )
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
        usecase: SendPaymentAccountChangedUseCase,
    }

    fn setup(directory: FakeRecipientDirectory) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase = SendPaymentAccountChangedUseCase::new(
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

    fn request(change: &str, changed_by: Option<Uuid>) -> SendPaymentAccountChangedRequest {
        SendPaymentAccountChangedRequest {
            company_name: "Fazenda Santa Rita".to_string(),
            partner_name: "João".to_string(),
            method: "pix".to_string(),
            change: change.to_string(),
            primary: true,
            changed_by,
            inbox: inbox("notification.PartnerPaymentAccountChanged"),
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
                request("added", Some(carla.user_id)),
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
                .all(|delivery| delivery.template() == Template::PaymentAccountChanged)
        );
    }

    #[tokio::test]
    async fn the_notice_of_an_added_account_says_who_added_it_the_method_and_that_it_is_the_primary()
     {
        let company_id = Uuid::now_v7();
        let (ana, carla) = (ana(), carla());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana), member(&carla)]),
        );

        setup
            .usecase
            .handle(
                &Actor::system(None, company_id),
                request("added", Some(carla.user_id)),
            )
            .await
            .unwrap();

        let email = &setup.gateway.sent()[0];
        assert_eq!(
            email.subject.as_deref(),
            Some("Forma de pagamento de João cadastrada")
        );
        assert_eq!(
            email.body,
            "Carla cadastrou uma forma de pagamento (PIX) do parceiro João na companhia Fazenda Santa Rita. Ela é a forma de pagamento principal desse parceiro. Se você não reconhece essa alteração, confira no Safra antes de pagar esse parceiro."
        );
    }

    #[tokio::test]
    async fn the_notice_of_a_changed_account_says_it_was_changed() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]));
        let changed = SendPaymentAccountChangedRequest {
            method: "bank_account".to_string(),
            primary: false,
            ..request("updated", Some(ana.user_id))
        };

        setup
            .usecase
            .handle(&Actor::system(None, company_id), changed)
            .await
            .unwrap();

        let email = &setup.gateway.sent()[0];
        assert_eq!(
            email.subject.as_deref(),
            Some("Forma de pagamento de João alterada")
        );
        assert_eq!(
            email.body,
            "Ana alterou uma forma de pagamento (conta bancária) do parceiro João na companhia Fazenda Santa Rita. Se você não reconhece essa alteração, confira no Safra antes de pagar esse parceiro."
        );
    }

    #[tokio::test]
    async fn the_owner_who_made_the_change_is_also_told() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana), owner(&bruno)]),
        );

        setup
            .usecase
            .handle(
                &Actor::system(None, company_id),
                request("updated", Some(ana.user_id)),
            )
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 4);
        assert_eq!(sent[0].destination, "ana@example.com");
        assert!(
            sent.iter()
                .all(|message| message.body.starts_with("Ana alterou"))
        );
    }

    #[tokio::test]
    async fn a_change_without_a_user_is_said_to_come_from_an_integration() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request("added", None))
            .await
            .unwrap();

        assert!(
            setup.gateway.sent()[0]
                .body
                .starts_with("Uma integração cadastrou uma forma de pagamento (PIX)")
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
                request("updated", Some(Uuid::now_v7())),
            )
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 2);
        assert!(sent[0].body.starts_with("Um membro alterou"));
    }

    #[tokio::test]
    async fn the_notice_never_holds_the_key_or_the_account() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]));

        setup
            .usecase
            .handle(
                &Actor::system(None, company_id),
                request("added", Some(ana.user_id)),
            )
            .await
            .unwrap();

        for message in setup.gateway.sent() {
            let text = format!("{:?} {}", message.subject, message.body);
            assert!(
                !text.chars().any(|character| character.is_ascii_digit()),
                "{text}"
            );
        }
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
            .handle(&Actor::system(None, company_id), request("added", None))
            .await
            .unwrap();

        assert!(setup.gateway.sent().is_empty());
    }

    #[tokio::test]
    async fn a_company_without_owners_records_only_the_inbox_entry() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![member(&ana())]));
        let request = request("added", None);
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
    async fn an_event_already_in_the_inbox_sends_nothing() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));
        let first = request("added", None);
        let again = SendPaymentAccountChangedRequest {
            inbox: first.inbox,
            ..request("added", None)
        };
        let actor = Actor::system(None, company_id);
        setup.usecase.handle(&actor, first).await.unwrap();

        let second = setup.usecase.handle(&actor, again).await.unwrap();

        assert!(second.data.is_empty());
        assert_eq!(setup.gateway.sent().len(), 2);
        assert_eq!(setup.repository.all().len(), 2);
        assert_eq!(setup.repository.actions().len(), 2);
    }

    #[tokio::test]
    async fn a_company_without_members_records_only_the_inbox_entry() {
        let setup = setup(FakeRecipientDirectory::default());
        let request = request("updated", Some(Uuid::now_v7()));
        let entry = request.inbox;

        let deliveries = setup
            .usecase
            .handle(&Actor::system(None, Uuid::now_v7()), request)
            .await
            .unwrap()
            .data;

        assert!(deliveries.is_empty());
        assert!(setup.gateway.sent().is_empty());
        assert!(setup.repository.all().is_empty());
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn a_retry_after_a_failed_send_tells_only_who_is_still_missing() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let members = || {
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana), owner(&bruno)])
        };
        let repository = Arc::new(FakeDeliveryRepository::default());
        let usecase_with = |gateway: Arc<FakeMessageGateway>| {
            SendPaymentAccountChangedUseCase::new(
                repository.clone(),
                Arc::new(members()),
                gateway,
                APP_NAME.to_string(),
            )
        };
        let actor = Actor::system(None, company_id);
        let first = request("added", None);
        let entry = first.inbox;
        let again = SendPaymentAccountChangedRequest {
            inbox: entry,
            ..request("added", None)
        };

        let failed = usecase_with(Arc::new(FakeMessageGateway::failing_after(1)))
            .handle(&actor, first)
            .await;
        assert!(matches!(failed, Err(UseCaseError::Gateway { .. })));
        assert_eq!(repository.all().len(), 1);
        assert!(!repository.inbox_has(&entry));
        let retry = Arc::new(FakeMessageGateway::default());

        let deliveries = usecase_with(retry.clone())
            .handle(&actor, again)
            .await
            .unwrap()
            .data;

        assert_eq!(deliveries.len(), 3);
        assert_eq!(retry.sent().len(), 3);
        assert_eq!(repository.all().len(), 4);
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn the_audit_record_holds_the_template_and_never_the_notice_text() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]));

        setup
            .usecase
            .handle(
                &Actor::system(None, company_id),
                request("added", Some(ana.user_id)),
            )
            .await
            .unwrap();

        let actions = setup.repository.actions();
        assert!(actions.iter().all(|action| action.before.is_none()));
        let after = actions[0].after.as_ref().unwrap();
        assert_eq!(after["template"], "payment_account_changed");
        for action in &actions {
            let stored = serde_json::to_string(action).unwrap();
            for text in ["João", "Fazenda Santa Rita", "forma de pagamento"] {
                assert!(!stored.contains(text), "{stored}");
            }
        }
    }

    #[tokio::test]
    async fn only_the_system_sends_it() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));

        assert!(matches!(
            setup
                .usecase
                .handle(&user_actor(company_id), request("added", None))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert!(setup.gateway.sent().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_unknown_method_and_sends_nothing() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));
        let request = SendPaymentAccountChangedRequest {
            method: "ted".to_string(),
            ..request("added", None)
        };
        let entry = request.inbox;

        let result = setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "method",
                ..
            }))
        ));
        assert!(setup.gateway.sent().is_empty());
        assert!(!setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn rejects_a_change_other_than_added_or_updated_and_sends_nothing() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));
        let request = request("removed", None);
        let entry = request.inbox;

        let result = setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "change",
                ..
            }))
        ));
        assert!(setup.gateway.sent().is_empty());
        assert!(!setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn every_notice_is_audited_with_its_owner_as_subject() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana), owner(&bruno)]),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request("added", None))
            .await
            .unwrap();

        let actions = setup.repository.actions();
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
