use std::fmt;

use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::Channel;
use uuid::Uuid;

use crate::enterprise::value_objects::Template;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Delivery {
    id: Uuid,
    event_id: Uuid,
    user_id: Uuid,
    channel: Channel,
    destination: String,
    template: Template,
    provider_message_id: Option<String>,
    sent_at: DateTime<Utc>,
}

pub(crate) struct DeliveryFields {
    pub(crate) event_id: Uuid,
    pub(crate) user_id: Uuid,
    pub(crate) channel: Channel,
    pub(crate) destination: String,
    pub(crate) template: Template,
    pub(crate) provider_message_id: Option<String>,
    pub(crate) sent_at: DateTime<Utc>,
}

impl Delivery {
    pub(crate) fn new(fields: DeliveryFields) -> Result<Self, DomainError> {
        Self::restore(Uuid::now_v7(), fields)
    }

    pub(crate) fn restore(id: Uuid, fields: DeliveryFields) -> Result<Self, DomainError> {
        if fields.destination.trim().is_empty() {
            return Err(DomainError::invalid("destination", "Informe o destino."));
        }
        Ok(Self {
            id,
            event_id: fields.event_id,
            user_id: fields.user_id,
            channel: fields.channel,
            destination: fields.destination,
            template: fields.template,
            provider_message_id: fields.provider_message_id,
            sent_at: fields.sent_at,
        })
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn event_id(&self) -> Uuid {
        self.event_id
    }

    pub(crate) fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub(crate) fn channel(&self) -> Channel {
        self.channel
    }

    pub(crate) fn destination(&self) -> &str {
        &self.destination
    }

    pub(crate) fn template(&self) -> Template {
        self.template
    }

    pub(crate) fn provider_message_id(&self) -> Option<&str> {
        self.provider_message_id.as_deref()
    }

    pub(crate) fn sent_at(&self) -> DateTime<Utc> {
        self.sent_at
    }
}

impl fmt::Debug for Delivery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Delivery")
            .field("id", &self.id)
            .field("event_id", &self.event_id)
            .field("user_id", &self.user_id)
            .field("channel", &self.channel)
            .field("template", &self.template)
            .field("sent_at", &self.sent_at)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn fields(event_id: Uuid, user_id: Uuid, channel: Channel) -> DeliveryFields {
        DeliveryFields {
            event_id,
            user_id,
            channel,
            destination: "ana@example.com".into(),
            template: Template::LoginCode,
            provider_message_id: Some("msg-1".into()),
            sent_at: Utc::now(),
        }
    }

    #[test]
    fn new_generates_the_id_and_keeps_the_fields() {
        let event_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();

        let delivery = Delivery::new(fields(event_id, user_id, Channel::Email)).unwrap();

        assert_eq!(delivery.event_id(), event_id);
        assert_eq!(delivery.user_id(), user_id);
        assert_eq!(delivery.channel(), Channel::Email);
        assert_eq!(delivery.destination(), "ana@example.com");
        assert_eq!(delivery.template(), Template::LoginCode);
        assert_eq!(delivery.provider_message_id(), Some("msg-1"));
        assert_ne!(delivery.id(), Uuid::nil());
    }

    #[test]
    fn new_rejects_a_blank_destination() {
        let mut fields = fields(Uuid::now_v7(), Uuid::now_v7(), Channel::Email);
        fields.destination = "  ".into();

        assert!(matches!(
            Delivery::new(fields),
            Err(DomainError::Invalid {
                field: "destination",
                ..
            })
        ));
    }

    #[test]
    fn restore_keeps_the_id() {
        let id = Uuid::now_v7();

        let delivery = Delivery::restore(
            id,
            fields(Uuid::now_v7(), Uuid::now_v7(), Channel::WhatsApp),
        )
        .unwrap();

        assert_eq!(delivery.id(), id);
    }

    #[test]
    fn debug_hides_the_destination() {
        let delivery =
            Delivery::new(fields(Uuid::now_v7(), Uuid::now_v7(), Channel::Email)).unwrap();

        assert!(!format!("{delivery:?}").contains("ana@example.com"));
    }
}
