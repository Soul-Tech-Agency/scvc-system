use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, MovementRegistered,
};

use crate::application::usecases::movement::apply::{ApplyMovementRequest, ApplyMovementUseCase};

pub(crate) struct MovementRegisteredSubscriber {
    usecase: ApplyMovementUseCase,
}

impl MovementRegisteredSubscriber {
    pub(crate) fn new(usecase: ApplyMovementUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for MovementRegisteredSubscriber {
    fn name(&self) -> &'static str {
        "finance.MovementRegistered"
    }

    fn event_type(&self) -> &'static str {
        MovementRegistered::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let movement = event
            .decode::<MovementRegistered>()
            .map_err(|_| "invalid MovementRegistered payload")?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, movement.company_id),
                ApplyMovementRequest {
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                    movement,
                },
            )
            .await?;
        tracing::debug!(event_id = %event.id, applied = response.applied, "MovementRegistered handled");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::Utc;
    use shared_kernel::Caller;
    use shared_kernel::events::BalanceChange;
    use shared_kernel::value_objects::MovementKind;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::movement::apply::MovementRepositories;

    fn subscriber(fake: &Arc<FakeFinance>) -> MovementRegisteredSubscriber {
        MovementRegisteredSubscriber::new(ApplyMovementUseCase::new(
            MovementRepositories {
                writer: fake.clone(),
                purchases: fake.clone(),
                sales: fake.clone(),
                withdrawals: fake.clone(),
                input_purchases: fake.clone(),
                titles: fake.clone(),
                board_prices: fake.clone(),
                settings: fake.clone(),
                categories: fake.clone(),
            },
            FakePorts::new().ports(),
        ))
    }

    #[tokio::test]
    async fn applies_an_exit_once_per_event() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let event = EventEnvelope::new(
            &Caller::system(None),
            &MovementRegistered {
                movement_id: Uuid::now_v7(),
                company_id,
                product_id,
                category: "grain".into(),
                kind: MovementKind::Exit,
                transfer_purpose: None,
                counterparty_id: None,
                source_ticket_id: None,
                input_purchase_id: None,
                purchase_id: None,
                reverses_id: None,
                reversed_kind: None,
                reversed_transfer_purpose: None,
                occurred_at: Utc::now(),
                changes: vec![BalanceChange {
                    company_id,
                    product_id,
                    owner_id: None,
                    harvest_id: None,
                    delta: -1_000,
                }],
            },
        );
        let subscriber = subscriber(&fake);

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_eq!(fake.state().sales.len(), 1);
        assert_eq!(subscriber.name(), "finance.MovementRegistered");
        assert_eq!(subscriber.event_type(), "MovementRegistered");
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload() {
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::ProductPurged {
                product_id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
            },
        );
        event.payload = serde_json::json!({ "movement": 1 });
        assert!(
            subscriber(&FakeFinance::new())
                .handle(&event)
                .await
                .is_err()
        );
    }
}
