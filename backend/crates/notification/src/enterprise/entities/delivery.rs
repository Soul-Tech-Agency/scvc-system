use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::Channel;
use uuid::Uuid;

use crate::enterprise::value_objects::delivery::destination::Destination;
use crate::enterprise::value_objects::delivery::template::Template;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivery {
    id: Uuid,
    event_id: Uuid,
    user_id: Uuid,
    destination: Destination,
    template: Template,
    provider_message_id: Option<String>,
    sent_at: DateTime<Utc>,
}

pub struct DeliveryRecord {
    pub id: Uuid,
    pub event_id: Uuid,
    pub user_id: Uuid,
    pub channel: Channel,
    pub destination: String,
    pub template: Template,
    pub provider_message_id: Option<String>,
    pub sent_at: DateTime<Utc>,
}

impl Delivery {
    pub fn new(
        event_id: Uuid,
        user_id: Uuid,
        destination: Destination,
        template: Template,
        provider_message_id: Option<&str>,
    ) -> Result<Self, DomainError> {
        check_channel(template, destination.channel())?;

        Ok(Self {
            id: Uuid::now_v7(),
            event_id,
            user_id,
            destination,
            template,
            provider_message_id: clean(provider_message_id),
            sent_at: Utc::now(),
        })
    }

    pub fn restore(record: DeliveryRecord) -> Result<Self, DomainError> {
        let destination = Destination::new(record.channel, &record.destination)?;
        check_channel(record.template, record.channel)?;

        Ok(Self {
            id: record.id,
            event_id: record.event_id,
            user_id: record.user_id,
            destination,
            template: record.template,
            provider_message_id: clean(record.provider_message_id.as_deref()),
            sent_at: record.sent_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn event_id(&self) -> Uuid {
        self.event_id
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn channel(&self) -> Channel {
        self.destination.channel()
    }

    pub fn destination(&self) -> &Destination {
        &self.destination
    }

    pub fn template(&self) -> Template {
        self.template
    }

    pub fn provider_message_id(&self) -> Option<&str> {
        self.provider_message_id.as_deref()
    }

    pub fn sent_at(&self) -> DateTime<Utc> {
        self.sent_at
    }
}

fn check_channel(template: Template, channel: Channel) -> Result<(), DomainError> {
    if template.supports(channel) {
        Ok(())
    } else {
        Err(DomainError::Invalid {
            field: "channel",
            message: "Canal inválido para este modelo de mensagem.".to_string(),
        })
    }
}

fn clean(provider_message_id: Option<&str>) -> Option<String> {
    provider_message_id
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn email() -> Destination {
        Destination::new(Channel::Email, "ana@example.com").unwrap()
    }

    fn phone() -> Destination {
        Destination::new(Channel::WhatsApp, "+5514999999999").unwrap()
    }

    #[test]
    fn a_new_delivery_gets_a_v7_id_and_the_time_it_was_sent() {
        let before = Utc::now();
        let (event_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());

        let delivery = Delivery::new(
            event_id,
            user_id,
            email(),
            Template::MemberAdded,
            Some("abc"),
        )
        .unwrap();

        assert_eq!(delivery.id().get_version_num(), 7);
        assert_eq!(delivery.event_id(), event_id);
        assert_eq!(delivery.user_id(), user_id);
        assert_eq!(delivery.channel(), Channel::Email);
        assert_eq!(delivery.destination().as_str(), "ana@example.com");
        assert_eq!(delivery.template(), Template::MemberAdded);
        assert_eq!(delivery.provider_message_id(), Some("abc"));
        assert!(delivery.sent_at() >= before);
    }

    #[test]
    fn the_channel_is_the_one_of_the_destination() {
        let delivery = Delivery::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            phone(),
            Template::LoginCode,
            None,
        )
        .unwrap();

        assert_eq!(delivery.channel(), Channel::WhatsApp);
        assert_eq!(delivery.destination().as_str(), "+5514999999999");
    }

    #[test]
    fn rejects_a_template_on_a_channel_it_does_not_use() {
        assert!(matches!(
            Delivery::new(
                Uuid::now_v7(),
                Uuid::now_v7(),
                email(),
                Template::TicketsAwaitingStock,
                None
            ),
            Err(DomainError::Invalid {
                field: "channel",
                ..
            })
        ));
    }

    #[test]
    fn a_blank_provider_message_id_is_none() {
        let delivery = Delivery::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            phone(),
            Template::TicketsAwaitingStock,
            Some("  "),
        )
        .unwrap();

        assert_eq!(delivery.provider_message_id(), None);
    }

    fn record(channel: Channel, destination: &str, template: Template) -> DeliveryRecord {
        DeliveryRecord {
            id: Uuid::now_v7(),
            event_id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            channel,
            destination: destination.to_string(),
            template,
            provider_message_id: Some("ABC123".to_string()),
            sent_at: Utc::now(),
        }
    }

    #[test]
    fn restore_keeps_the_stored_id_and_values() {
        let record = record(Channel::WhatsApp, "+5514999999999", Template::MemberAdded);
        let (id, event_id, user_id, sent_at) =
            (record.id, record.event_id, record.user_id, record.sent_at);

        let delivery = Delivery::restore(record).unwrap();

        assert_eq!(delivery.id(), id);
        assert_eq!(delivery.event_id(), event_id);
        assert_eq!(delivery.user_id(), user_id);
        assert_eq!(delivery.channel(), Channel::WhatsApp);
        assert_eq!(delivery.provider_message_id(), Some("ABC123"));
        assert_eq!(delivery.sent_at(), sent_at);
    }

    #[test]
    fn restore_rejects_a_destination_that_does_not_match_the_channel() {
        assert!(
            Delivery::restore(record(
                Channel::WhatsApp,
                "ana@example.com",
                Template::MemberAdded
            ))
            .is_err()
        );
    }

    #[test]
    fn restore_rejects_a_template_on_a_channel_it_does_not_use() {
        assert!(
            Delivery::restore(record(
                Channel::Email,
                "ana@example.com",
                Template::TicketsAwaitingStock
            ))
            .is_err()
        );
    }
}
