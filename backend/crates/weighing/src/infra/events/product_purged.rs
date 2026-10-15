use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, ProductPurged};

use crate::application::usecases::product_alias::unlink_product::{
    UnlinkPurgedProductRequest, UnlinkPurgedProductUseCase,
};

pub struct ProductPurgedSubscriber {
    usecase: UnlinkPurgedProductUseCase,
}

impl ProductPurgedSubscriber {
    pub fn new(usecase: UnlinkPurgedProductUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for ProductPurgedSubscriber {
    fn name(&self) -> &'static str {
        "weighing.ProductPurged"
    }

    fn event_type(&self) -> &'static str {
        ProductPurged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: ProductPurged = event
            .decode()
            .map_err(|_| "could not decode the ProductPurged payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                UnlinkPurgedProductRequest {
                    product_id: payload.product_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            product_aliases = response.data,
            "ProductPurged handled"
        );
        Ok(())
    }
}
