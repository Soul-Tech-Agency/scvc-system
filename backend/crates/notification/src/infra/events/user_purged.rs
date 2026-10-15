use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserPurged};
use tracing::Instrument;

use super::span;
use crate::application::usecases::delivery::purge_user::{
    PurgeUserDeliveriesRequest, PurgeUserDeliveriesUseCase,
};

pub struct UserPurgedSubscriber {
    usecase: PurgeUserDeliveriesUseCase,
}

impl UserPurgedSubscriber {
    pub fn new(usecase: PurgeUserDeliveriesUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserPurgedSubscriber {
    fn name(&self) -> &'static str {
        "notification.UserPurged"
    }

    fn event_type(&self) -> &'static str {
        UserPurged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: UserPurged = event
            .decode()
            .map_err(|_| "could not decode the UserPurged payload")?;

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                PurgeUserDeliveriesRequest {
                    user_id: payload.user_id,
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
            deliveries = response.data,
            "UserPurged handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::delivery_repository::FakeDeliveryRepository;
    use crate::enterprise::entities::delivery::Delivery;
    use crate::enterprise::value_objects::delivery::destination::Destination;
    use crate::enterprise::value_objects::delivery::template::Template;

    #[tokio::test]
    async fn deletes_the_deliveries_of_the_purged_user() {
        let user_id = Uuid::now_v7();
        let repository = Arc::new(FakeDeliveryRepository::with(vec![
            Delivery::new(
                Uuid::now_v7(),
                user_id,
                Destination::new(Channel::Email, "ana@example.com").unwrap(),
                Template::SignUpCode,
                None,
            )
            .unwrap(),
        ]));
        let subscriber =
            UserPurgedSubscriber::new(PurgeUserDeliveriesUseCase::new(repository.clone()));
        let event = EventEnvelope::new(&Caller::system(None), &UserPurged { user_id });

        subscriber.handle(&event).await.unwrap();

        assert!(repository.all().is_empty());
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "notification.UserPurged",
        }));
    }
}
