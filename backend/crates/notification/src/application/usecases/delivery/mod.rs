pub(crate) mod purge_old;
pub(crate) mod purge_user;
pub(crate) mod send_alert;
pub(crate) mod send_code;
pub(crate) mod send_member_added;

use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::value_objects::Channel;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::message_gateway::{Message, MessageGateway};
use crate::application::repositories::DeliveryRepository;
use crate::enterprise::entities::{Delivery, DeliveryFields};
use crate::enterprise::value_objects::Content;

const ACTION: &str = "notification.delivery.register";
const PERSONAL_FIELDS: [&str; 1] = ["/destination"];

pub(crate) struct Target {
    pub(crate) user_id: Uuid,
    pub(crate) channel: Channel,
    pub(crate) destination: String,
}

pub(crate) struct Sender {
    delivery_repository: Arc<dyn DeliveryRepository>,
    gateway: Arc<dyn MessageGateway>,
    app_name: String,
}

impl Sender {
    pub(crate) fn new(
        delivery_repository: Arc<dyn DeliveryRepository>,
        gateway: Arc<dyn MessageGateway>,
        app_name: String,
    ) -> Self {
        Self {
            delivery_repository,
            gateway,
            app_name,
        }
    }

    async fn is_processed(&self, inbox: &InboxEntry) -> Result<bool, UseCaseError> {
        Ok(self.delivery_repository.is_processed(inbox).await?)
    }

    async fn deliver(
        &self,
        caller: &Caller,
        inbox: &InboxEntry,
        targets: Vec<Target>,
        content: &Content,
    ) -> Result<Vec<Delivery>, UseCaseError> {
        let existing = self
            .delivery_repository
            .list_by_event(inbox.event_id)
            .await?;
        let mut delivered = Vec::new();
        for target in targets {
            if existing
                .iter()
                .any(|d| d.user_id() == target.user_id && d.channel() == target.channel)
            {
                continue;
            }
            let rendered = content.render(target.channel, &self.app_name);
            let message = Message {
                channel: target.channel,
                destination: target.destination,
                template: content.template(),
                subject: rendered.subject,
                body: rendered.body,
            };
            let provider_message_id = self.gateway.send(&message).await?;
            let delivery = Delivery::new(DeliveryFields {
                event_id: inbox.event_id,
                user_id: target.user_id,
                channel: message.channel,
                destination: message.destination,
                template: message.template,
                provider_message_id,
                sent_at: Utc::now(),
            })?;
            let action = ActionPerformed::new(caller, ACTION, "delivery", delivery.id())
                .after(snapshot(&delivery))
                .personal_fields(PERSONAL_FIELDS)
                .subject_ids([delivery.user_id()]);
            self.delivery_repository
                .register(&delivery, &action)
                .await?;
            delivered.push(delivery);
        }
        self.delivery_repository.record_inbox(inbox).await?;
        Ok(delivered)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), UseCaseError> {
        self.delivery_repository.record_inbox(inbox).await?;
        Ok(())
    }
}

fn snapshot(delivery: &Delivery) -> serde_json::Value {
    json!({
        "id": delivery.id(),
        "event_id": delivery.event_id(),
        "user_id": delivery.user_id(),
        "channel": delivery.channel().as_str(),
        "destination": delivery.destination(),
        "template": delivery.template().as_str(),
        "provider_message_id": delivery.provider_message_id(),
        "sent_at": delivery.sent_at(),
    })
}
