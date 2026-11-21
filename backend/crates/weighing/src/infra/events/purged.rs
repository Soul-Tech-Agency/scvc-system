use std::error::Error;

use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, PartnerPurged, ProductPurged,
};

use super::decode;
use crate::application::usecases::participant_alias::unlink_partner::{
    UnlinkPartnerRequest, UnlinkPartnerUseCase,
};
use crate::application::usecases::product_alias::unlink_product::{
    UnlinkProductRequest, UnlinkProductUseCase,
};

pub(crate) struct PartnerPurgedSubscriber {
    usecase: UnlinkPartnerUseCase,
}

impl PartnerPurgedSubscriber {
    pub(crate) fn new(usecase: UnlinkPartnerUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for PartnerPurgedSubscriber {
    fn name(&self) -> &'static str {
        "weighing.PartnerPurged"
    }

    fn event_type(&self) -> &'static str {
        PartnerPurged::TYPE
    }

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let payload = decode::<PartnerPurged>(event)?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                UnlinkPartnerRequest {
                    partner_id: payload.partner_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(aliases = ?response.unlinked, "partner aliases unlinked");
        Ok(())
    }
}

pub(crate) struct ProductPurgedSubscriber {
    usecase: UnlinkProductUseCase,
}

impl ProductPurgedSubscriber {
    pub(crate) fn new(usecase: UnlinkProductUseCase) -> Self {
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

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let payload = decode::<ProductPurged>(event)?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                UnlinkProductRequest {
                    product_id: payload.product_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(aliases = ?response.unlinked, "product aliases unlinked");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::Caller;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;

    #[tokio::test]
    async fn subscribe_with_stable_names_and_record_the_inbox() {
        let fake = FakeWeighing::new();
        let partner = PartnerPurgedSubscriber::new(UnlinkPartnerUseCase::new(fake.clone()));
        let product = ProductPurgedSubscriber::new(UnlinkProductUseCase::new(fake.clone()));
        let company_id = Uuid::now_v7();

        partner
            .handle(&EventEnvelope::new(
                &Caller::system(None),
                &PartnerPurged {
                    partner_id: Uuid::now_v7(),
                    company_id,
                },
            ))
            .await
            .unwrap();
        product
            .handle(&EventEnvelope::new(
                &Caller::system(None),
                &ProductPurged {
                    product_id: Uuid::now_v7(),
                    company_id,
                },
            ))
            .await
            .unwrap();

        assert_eq!(
            (partner.name(), partner.event_type()),
            ("weighing.PartnerPurged", "PartnerPurged")
        );
        assert_eq!(
            (product.name(), product.event_type()),
            ("weighing.ProductPurged", "ProductPurged")
        );
        assert_eq!(fake.inbox_len(), 2);
        assert_eq!(fake.actions()[0].company_id, Some(company_id));
        let _: Arc<FakeWeighing> = fake;
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload_without_echoing_it() {
        let subscriber =
            PartnerPurgedSubscriber::new(UnlinkPartnerUseCase::new(FakeWeighing::new()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &PartnerPurged {
                partner_id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
            },
        );
        event.payload = serde_json::json!({ "name": "Marco" });

        let error = subscriber.handle(&event).await.unwrap_err();

        assert_eq!(error.to_string(), "invalid PartnerPurged payload");
    }
}
