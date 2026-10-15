use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::Channel;
use uuid::Uuid;

use crate::enterprise::value_objects::contact::Contact;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactChange {
    id: Uuid,
    user_id: Uuid,
    contact: Contact,
    created_at: DateTime<Utc>,
}

pub struct ContactChangeRecord {
    pub id: Uuid,
    pub user_id: Uuid,
    pub channel: Channel,
    pub destination: String,
    pub created_at: DateTime<Utc>,
}

impl ContactChange {
    pub fn new(user_id: Uuid, contact: Contact) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            user_id,
            contact,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: ContactChangeRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            user_id: record.user_id,
            contact: Contact::of_channel(record.channel, &record.destination)?,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn contact(&self) -> &Contact {
        &self.contact
    }

    pub fn channel(&self) -> Channel {
        self.contact.channel()
    }

    pub fn destination(&self) -> &str {
        self.contact.as_str()
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::{Email, Phone};

    use super::*;

    fn new_email() -> Contact {
        Contact::Email(Email::new("nova@example.com").unwrap())
    }

    #[test]
    fn a_new_email_goes_by_email_to_the_normalized_address() {
        let change = ContactChange::new(Uuid::now_v7(), new_email()).unwrap();

        assert_eq!(change.channel(), Channel::Email);
        assert_eq!(change.destination(), "nova@example.com");
    }

    #[test]
    fn a_new_phone_goes_by_whatsapp_to_the_number_in_e164() {
        let change = ContactChange::new(
            Uuid::now_v7(),
            Contact::Phone(Phone::new("(14) 97777-6666").unwrap()),
        )
        .unwrap();

        assert_eq!(change.channel(), Channel::WhatsApp);
        assert_eq!(change.destination(), "+5514977776666");
    }

    #[test]
    fn restore_keeps_the_stored_id() {
        let change = ContactChange::new(Uuid::now_v7(), new_email()).unwrap();

        let restored = ContactChange::restore(ContactChangeRecord {
            id: change.id(),
            user_id: change.user_id(),
            channel: change.channel(),
            destination: change.destination().to_string(),
            created_at: change.created_at(),
        })
        .unwrap();

        assert_eq!(restored, change);
    }

    #[test]
    fn restore_rejects_a_destination_that_does_not_fit_its_channel() {
        let restored = ContactChange::restore(ContactChangeRecord {
            id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            channel: Channel::WhatsApp,
            destination: "nova@example.com".to_string(),
            created_at: Utc::now(),
        });

        assert!(matches!(
            restored,
            Err(DomainError::Invalid { field: "phone", .. })
        ));
    }
}
