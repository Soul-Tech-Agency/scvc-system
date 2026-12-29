use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::Channel;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Outgoing, changed_by_name, deliver, owners, require_system};
use crate::application::gateways::message_gateway::MessageGateway;
use crate::application::ports::recipient_directory::RecipientDirectory;
use crate::application::repositories::traits::delivery_repository::DeliveryRepository;
use crate::enterprise::entities::delivery::Delivery;
use crate::enterprise::value_objects::delivery::awaiting_link::Personal;
use crate::enterprise::value_objects::delivery::content::Content;

const SENT_OUTSIDE_THE_SYSTEM: bool = false;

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

/// The bell replaced the e-mail and WhatsApp of this notice (user, 2026-12-29): the event is only
/// recorded as handled.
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
        content.render(Channel::WhatsApp, &self.app_name)?;
        let outgoing = owners(&members)
            .filter(|_| SENT_OUTSIDE_THE_SYSTEM)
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

    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{
        APP_NAME, ana, bruno, inbox, owner, user_actor,
    };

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
    async fn the_reopen_is_recorded_as_handled_and_nothing_is_sent() {
        let company_id = Uuid::now_v7();
        let (ana, bruno) = (ana(), bruno());
        let setup = setup(
            FakeRecipientDirectory::default()
                .with_members(company_id, vec![owner(&ana), owner(&bruno)]),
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
}
