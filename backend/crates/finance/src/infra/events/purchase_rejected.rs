use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, PurchaseRejected};

use crate::application::usecases::movement::reject_purchase::{
    RejectPurchaseRequest, RejectPurchaseUseCase,
};

pub(crate) struct PurchaseRejectedSubscriber {
    usecase: RejectPurchaseUseCase,
}

impl PurchaseRejectedSubscriber {
    pub(crate) fn new(usecase: RejectPurchaseUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for PurchaseRejectedSubscriber {
    fn name(&self) -> &'static str {
        "finance.PurchaseRejected"
    }

    fn event_type(&self) -> &'static str {
        PurchaseRejected::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload = event
            .decode::<PurchaseRejected>()
            .map_err(|_| "invalid PurchaseRejected payload")?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RejectPurchaseRequest {
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                    purchase_id: payload.purchase_id,
                    code: payload.code,
                },
            )
            .await?;
        tracing::debug!(event_id = %event.id, applied = response.applied, "PurchaseRejected handled");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::enterprise::entities::purchase::tests::purchase;
    use crate::enterprise::value_objects::CommercialStatus;

    #[tokio::test]
    async fn cancels_the_purchase_of_the_events_company() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let bought = purchase(company_id, 1_000);
        fake.add_purchase(bought.clone());
        let subscriber = PurchaseRejectedSubscriber::new(RejectPurchaseUseCase::new(
            fake.clone(),
            fake.clone(),
            fake.clone(),
        ));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &PurchaseRejected {
                purchase_id: bought.id(),
                company_id,
                code: "insufficient_stock".into(),
            },
        );

        subscriber.handle(&event).await.unwrap();

        assert_eq!(
            fake.purchase(bought.id()).unwrap().status(),
            CommercialStatus::Canceled
        );
        assert_eq!(subscriber.name(), "finance.PurchaseRejected");
        assert_eq!(subscriber.event_type(), "PurchaseRejected");
    }
}
