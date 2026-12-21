use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Outgoing, changed_by_name, deliver, owners, require_system};
use crate::application::gateways::message_gateway::MessageGateway;
use crate::application::ports::recipient_directory::RecipientDirectory;
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::awaiting_link::Personal;
use crate::enterprise::value_objects::delivery::content::Content;

pub struct SendAccountPeriodReopenedRequest {
    pub account_name: Option<String>,
    pub months: Vec<NaiveDate>,
    pub company_months: Vec<NaiveDate>,
    pub reopened_by: Uuid,
    pub reason: Personal,
    pub inbox: InboxEntry,
}

pub struct SendAccountPeriodReopenedResponse {
    pub data: Vec<Delivery>,
}

pub struct SendAccountPeriodReopenedUseCase {
    delivery_repository: Arc<dyn DeliveryRepository>,
    recipient_directory: Arc<dyn RecipientDirectory>,
    message_gateway: Arc<dyn MessageGateway>,
    app_name: String,
}

impl SendAccountPeriodReopenedUseCase {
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
        request: SendAccountPeriodReopenedRequest,
    ) -> Result<SendAccountPeriodReopenedResponse, UseCaseError> {
        require_system(actor)?;
        if self
            .delivery_repository
            .inbox_contains(&request.inbox)
            .await?
        {
            return Ok(SendAccountPeriodReopenedResponse { data: Vec::new() });
        }

        let members = self.recipient_directory.members(actor.company_id()).await?;
        let content = Content::AccountPeriodReopened {
            account_name: request.account_name,
            reopened_by_name: changed_by_name(&members, Some(request.reopened_by)),
            months: request.months,
            company_months: request.company_months,
            reason: request.reason,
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

        Ok(SendAccountPeriodReopenedResponse { data: deliveries })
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

    const REASON: &str = "Nota de energia lançada na conta errada";

    struct Setup {
        repository: Arc<FakeDeliveryRepository>,
        gateway: Arc<FakeMessageGateway>,
        usecase: SendAccountPeriodReopenedUseCase,
    }

    fn setup(directory: FakeRecipientDirectory) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
        let usecase = SendAccountPeriodReopenedUseCase::new(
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

    fn month(month: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, month, 1).unwrap()
    }

    fn request(reopened_by: Uuid) -> SendAccountPeriodReopenedRequest {
        SendAccountPeriodReopenedRequest {
            account_name: Some("Caixa".to_string()),
            months: vec![month(10), month(11)],
            company_months: vec![month(10)],
            reopened_by,
            reason: Personal::new(REASON),
            inbox: inbox("notification.AccountPeriodReopened"),
        }
    }

    #[tokio::test]
    async fn ac36_tells_each_owner_by_email_and_whatsapp() {
        let company_id = Uuid::now_v7();
        let (ana, bruno, carla) = (ana(), bruno(), carla());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana), member(&carla), owner(&bruno)]),
        );

        let deliveries = setup
            .usecase
            .handle(&Actor::system(None, company_id), request(ana.user_id))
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
                .all(|delivery| delivery.template() == Template::AccountPeriodReopened)
        );
    }

    #[tokio::test]
    async fn ac36_the_notice_says_who_reopened_what_and_the_reason() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana), owner(&bruno)]),
        );

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(bruno.user_id))
            .await
            .unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(
            sent[0].subject.as_deref(),
            Some("Conta Caixa reaberta em 10/2026")
        );
        let body = format!(
            "{} reabriu a conta Caixa em 10/2026 e 11/2026. Com isso, o mês 10/2026 também foi reaberto no financeiro. Motivo: «{REASON}». Se você não reconhece essa reabertura, confira no Safra.",
            bruno.name
        );
        assert_eq!(sent[0].body, body);
        assert_eq!(sent[1].body, body);
    }

    #[tokio::test]
    async fn a_reopen_by_someone_no_longer_a_member_is_said_to_come_from_a_member() {
        let company_id = Uuid::now_v7();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]));

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(Uuid::now_v7()))
            .await
            .unwrap();

        assert!(
            setup.gateway.sent()[0]
                .body
                .starts_with("Um membro reabriu a conta Caixa")
        );
    }

    #[tokio::test]
    async fn the_owners_of_another_company_are_not_told() {
        let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
        let ana = ana();
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![member(&ana)])
                .with_members(other_company, vec![owner(&bruno())]),
        );
        let request = request(ana.user_id);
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
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]));
        let first = request(ana.user_id);
        let again = SendAccountPeriodReopenedRequest {
            inbox: first.inbox,
            ..request(ana.user_id)
        };
        let actor = Actor::system(None, company_id);
        setup.usecase.handle(&actor, first).await.unwrap();

        let second = setup.usecase.handle(&actor, again).await.unwrap();

        assert!(second.data.is_empty());
        assert_eq!(setup.gateway.sent().len(), 2);
        assert_eq!(setup.repository.all().len(), 2);
    }

    #[tokio::test]
    async fn the_audit_record_holds_the_template_and_never_the_reason() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]));

        setup
            .usecase
            .handle(&Actor::system(None, company_id), request(ana.user_id))
            .await
            .unwrap();

        let actions = setup.repository.actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(
            actions[0].after.as_ref().unwrap()["template"],
            "account_period_reopened"
        );
        for action in &actions {
            assert_eq!(action.subject_ids, [ana.user_id]);
            let stored = serde_json::to_string(action).unwrap();
            for text in ["energia", "Caixa"] {
                assert!(!stored.contains(text), "{stored}");
            }
        }
    }

    #[tokio::test]
    async fn rejects_a_reopen_without_months_without_the_reason_in_the_error() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]));
        let request = SendAccountPeriodReopenedRequest {
            months: Vec::new(),
            ..request(ana.user_id)
        };
        let entry = request.inbox;

        let result = setup
            .usecase
            .handle(&Actor::system(None, company_id), request)
            .await;

        let Err(error) = result else {
            panic!("expected an error");
        };
        assert!(matches!(
            error,
            UseCaseError::Domain(DomainError::Invalid {
                field: "months",
                ..
            })
        ));
        assert!(!error.to_string().contains("energia"));
        assert!(!format!("{error:?}").contains("energia"));
        assert!(setup.gateway.sent().is_empty());
        assert!(!setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn only_the_system_sends_it() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]));

        assert!(matches!(
            setup
                .usecase
                .handle(&user_actor(company_id), request(ana.user_id))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert!(setup.gateway.sent().is_empty());
    }

    #[tokio::test]
    async fn a_failed_send_keeps_the_reason_out_of_the_error_and_the_retry_sends_only_the_rest() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let directory =
            FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]);
        let repository = Arc::new(FakeDeliveryRepository::default());
        let failing = Arc::new(FakeMessageGateway::failing_after(1));
        let actor = Actor::system(None, company_id);
        let first = request(ana.user_id);
        let inbox_entry = first.inbox;
        let directory = Arc::new(directory);

        let error = SendAccountPeriodReopenedUseCase::new(
            repository.clone(),
            directory.clone(),
            failing.clone(),
            APP_NAME.to_string(),
        )
        .handle(&actor, first)
        .await
        .err()
        .unwrap();

        for shown in [error.to_string(), format!("{error:?}")] {
            assert!(!shown.contains("energia"), "{shown}");
            assert!(!shown.contains("reabriu"), "{shown}");
        }
        assert_eq!(failing.sent().len(), 1);
        assert!(!repository.inbox_has(&inbox_entry));

        let healthy = Arc::new(FakeMessageGateway::default());
        let retried = SendAccountPeriodReopenedUseCase::new(
            repository.clone(),
            directory,
            healthy.clone(),
            APP_NAME.to_string(),
        )
        .handle(
            &actor,
            SendAccountPeriodReopenedRequest {
                inbox: inbox_entry,
                ..request(ana.user_id)
            },
        )
        .await
        .unwrap();

        assert_eq!(retried.data.len(), 1);
        assert_eq!(healthy.sent()[0].channel, Channel::WhatsApp);
        assert_eq!(repository.all().len(), 2);
        assert!(repository.inbox_has(&inbox_entry));
    }

    #[tokio::test]
    async fn the_deliveries_returned_never_show_the_reason() {
        let company_id = Uuid::now_v7();
        let ana = ana();
        let setup =
            setup(FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana)]));

        let deliveries = setup
            .usecase
            .handle(&Actor::system(None, company_id), request(ana.user_id))
            .await
            .unwrap()
            .data;

        for delivery in &deliveries {
            assert!(!format!("{delivery:?}").contains("energia"));
        }
        assert!(!format!("{:?}", request(ana.user_id).reason).contains("energia"));
    }
}
