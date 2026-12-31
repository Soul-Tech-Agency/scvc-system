use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    AccountPeriodReopened, Event, EventEnvelope, EventSubscriber, InboxEntry,
};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::send_account_period_reopened::{
    SendAccountPeriodReopenedRequest, SendAccountPeriodReopenedUseCase,
};
use crate::enterprise::value_objects::delivery::awaiting_link::Personal;

pub struct AccountPeriodReopenedSubscriber {
    usecase: SendAccountPeriodReopenedUseCase,
}

impl AccountPeriodReopenedSubscriber {
    pub fn new(usecase: SendAccountPeriodReopenedUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for AccountPeriodReopenedSubscriber {
    fn name(&self) -> &'static str {
        "notification.AccountPeriodReopened"
    }

    fn event_type(&self) -> &'static str {
        AccountPeriodReopened::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: AccountPeriodReopened = event
            .decode()
            .map_err(|_| "could not decode the AccountPeriodReopened payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                SendAccountPeriodReopenedRequest {
                    account_name: payload.account_name,
                    months: payload.months,
                    company_months: payload.company_months,
                    reopened_by: payload.reopened_by,
                    reason: Personal::new(payload.reason),
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .instrument(span(self.name(), event))
            .await?;

        tracing::debug!(
            event_id = %event.id,
            deliveries = response.data.len(),
            "AccountPeriodReopened handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{NaiveDate, Utc};
    use shared_kernel::Caller;
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::application::ports::fakes::recipient_directory::FakeRecipientDirectory;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::application::usecases::delivery::fixtures::{ana, owner};

    const REASON: &str = "Nota de energia lançada na conta errada";

    struct Setup {
        repository: Arc<FakeDeliveryRepository>,
        gateway: Arc<FakeMessageGateway>,
        subscriber: AccountPeriodReopenedSubscriber,
    }

    fn setup(company_id: Uuid, gateway: FakeMessageGateway) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(gateway);
        let subscriber =
            AccountPeriodReopenedSubscriber::new(SendAccountPeriodReopenedUseCase::new(
                repository.clone(),
                Arc::new(
                    FakeRecipientDirectory::default().with_members(company_id, vec![owner(&ana())]),
                ),
                gateway.clone(),
                "Safra".to_string(),
            ));
        Setup {
            repository,
            gateway,
            subscriber,
        }
    }

    fn event(company_id: Uuid, months: Vec<NaiveDate>) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &AccountPeriodReopened {
                company_id,
                account_id: Uuid::now_v7(),
                months,
                company_months: Vec::new(),
                reopened_by: Uuid::now_v7(),
                reason: REASON.to_string(),
                occurred_at: Utc::now(),
                account_name: None,
            },
        )
    }

    fn october() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()
    }

    #[tokio::test]
    async fn tells_the_owners_of_the_company_in_the_event() {
        let company_id = Uuid::now_v7();
        let setup = setup(company_id, FakeMessageGateway::default());
        let event = event(company_id, vec![october()]);

        setup.subscriber.handle(&event).await.unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(sent.len(), 2);
        assert_eq!(
            sent[0].subject.as_deref(),
            Some("Conta reaberta em 10/2026")
        );
        assert!(sent[1].body.contains(REASON));
        assert!(setup.repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.AccountPeriodReopened",
        }));
    }

    #[tokio::test]
    async fn a_failed_send_returns_an_error_without_the_reason_or_the_message() {
        let company_id = Uuid::now_v7();
        let setup = setup(company_id, FakeMessageGateway::failing_after(0));

        let error = setup
            .subscriber
            .handle(&event(company_id, vec![october()]))
            .await
            .unwrap_err();

        for shown in [error.to_string(), format!("{error:?}")] {
            assert!(!shown.contains("energia"), "{shown}");
            assert!(!shown.contains("reabriu"), "{shown}");
        }
    }

    #[tokio::test]
    async fn invalid_months_fail_the_event_without_the_reason() {
        let company_id = Uuid::now_v7();
        let setup = setup(company_id, FakeMessageGateway::default());

        let error = setup
            .subscriber
            .handle(&event(company_id, Vec::new()))
            .await
            .unwrap_err();

        for shown in [error.to_string(), format!("{error:?}")] {
            assert!(!shown.contains("energia"), "{shown}");
        }
        assert!(setup.gateway.sent().is_empty());
    }

    #[tokio::test]
    async fn a_payload_that_cannot_be_decoded_fails_without_the_reason() {
        let company_id = Uuid::now_v7();
        let setup = setup(company_id, FakeMessageGateway::default());
        let mut event = event(company_id, vec![october()]);
        event.payload.as_object_mut().unwrap().remove("reopened_by");

        let error = setup.subscriber.handle(&event).await.unwrap_err();

        assert!(!error.to_string().contains("energia"));
        assert!(setup.gateway.sent().is_empty());
    }

    #[tokio::test]
    async fn the_notice_names_the_account_in_the_event() {
        let company_id = Uuid::now_v7();
        let setup = setup(company_id, FakeMessageGateway::default());
        let mut event = event(company_id, vec![october()]);
        event.payload["account_name"] = serde_json::json!("Caixa Sicredi");

        setup.subscriber.handle(&event).await.unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(
            sent[0].subject.as_deref(),
            Some("Conta Caixa Sicredi reaberta em 10/2026")
        );
        assert!(
            sent[1]
                .body
                .contains("reabriu a conta Caixa Sicredi em 10/2026."),
            "{}",
            sent[1].body
        );
    }

    #[tokio::test]
    async fn a_payload_without_the_account_name_says_an_account() {
        let company_id = Uuid::now_v7();
        let setup = setup(company_id, FakeMessageGateway::default());
        let mut event = event(company_id, vec![october()]);
        event
            .payload
            .as_object_mut()
            .unwrap()
            .remove("account_name");

        setup.subscriber.handle(&event).await.unwrap();

        let sent = setup.gateway.sent();
        assert_eq!(
            sent[0].subject.as_deref(),
            Some("Conta reaberta em 10/2026")
        );
        assert!(
            sent[1].body.contains("reabriu uma conta em 10/2026."),
            "{}",
            sent[1].body
        );
    }
}
