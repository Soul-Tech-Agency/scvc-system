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

    fn setup(company_id: Uuid) -> Setup {
        let repository = Arc::new(FakeDeliveryRepository::default());
        let gateway = Arc::new(FakeMessageGateway::default());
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
    async fn records_the_inbox_entry_and_sends_nothing() {
        let company_id = Uuid::now_v7();
        let setup = setup(company_id);
        let event = event(company_id, vec![october()]);

        setup.subscriber.handle(&event).await.unwrap();

        assert!(setup.gateway.sent().is_empty());
        assert!(setup.repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.AccountPeriodReopened",
        }));
    }

    #[tokio::test]
    async fn invalid_months_fail_the_event_without_the_reason() {
        let company_id = Uuid::now_v7();
        let setup = setup(company_id);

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
        let setup = setup(company_id);
        let mut event = event(company_id, vec![october()]);
        event.payload.as_object_mut().unwrap().remove("reopened_by");

        let error = setup.subscriber.handle(&event).await.unwrap_err();

        assert!(!error.to_string().contains("energia"));
        assert!(setup.gateway.sent().is_empty());
    }
}
