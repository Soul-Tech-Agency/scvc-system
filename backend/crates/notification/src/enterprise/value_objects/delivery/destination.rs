use shared_kernel::DomainError;
use shared_kernel::value_objects::{Channel, Email, Phone};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Destination {
    Email(Email),
    WhatsApp(Phone),
}

impl Destination {
    pub fn new(channel: Channel, value: &str) -> Result<Self, DomainError> {
        match channel {
            Channel::Email => Ok(Destination::Email(Email::new(value)?)),
            Channel::WhatsApp => Ok(Destination::WhatsApp(Phone::new(value)?)),
        }
    }

    pub fn channel(&self) -> Channel {
        match self {
            Destination::Email(_) => Channel::Email,
            Destination::WhatsApp(_) => Channel::WhatsApp,
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Destination::Email(email) => email.as_str(),
            Destination::WhatsApp(phone) => phone.as_str(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_email_destination_goes_by_email() {
        let destination = Destination::new(Channel::Email, " Ana@Example.com ").unwrap();

        assert_eq!(destination.channel(), Channel::Email);
        assert_eq!(destination.as_str(), "ana@example.com");
    }

    #[test]
    fn a_whatsapp_destination_is_the_phone_in_e164() {
        let destination = Destination::new(Channel::WhatsApp, "(14) 99999-9999").unwrap();

        assert_eq!(destination.channel(), Channel::WhatsApp);
        assert_eq!(destination.as_str(), "+5514999999999");
    }

    #[test]
    fn rejects_a_phone_sent_by_email() {
        assert!(matches!(
            Destination::new(Channel::Email, "+5514999999999"),
            Err(DomainError::Invalid { field: "email", .. })
        ));
    }

    #[test]
    fn rejects_an_email_sent_by_whatsapp() {
        assert!(matches!(
            Destination::new(Channel::WhatsApp, "ana@example.com"),
            Err(DomainError::Invalid { field: "phone", .. })
        ));
    }
}
