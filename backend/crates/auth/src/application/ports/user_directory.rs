use std::fmt;

use async_trait::async_trait;
use shared_kernel::DomainError;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{Channel, Email, Phone};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Contact {
    Email(Email),
    Phone(Phone),
}

impl Contact {
    pub(crate) fn parse(value: &str) -> Result<Self, DomainError> {
        if value.contains('@') {
            Ok(Self::Email(Email::new(value)?))
        } else {
            Ok(Self::Phone(Phone::new(value)?))
        }
    }

    pub(crate) fn as_str(&self) -> &str {
        match self {
            Self::Email(email) => email.as_str(),
            Self::Phone(phone) => phone.as_str(),
        }
    }

    pub(crate) fn channel(&self) -> Channel {
        match self {
            Self::Email(_) => Channel::Email,
            Self::Phone(_) => Channel::WhatsApp,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct DirectoryUser {
    pub id: Uuid,
    pub email: Email,
    pub phone: Phone,
    pub confirmed: bool,
}

impl fmt::Debug for DirectoryUser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DirectoryUser")
            .field("id", &self.id)
            .field("confirmed", &self.confirmed)
            .finish_non_exhaustive()
    }
}

#[async_trait]
pub trait UserDirectory: Send + Sync {
    async fn find_by_contact(
        &self,
        contact: &Contact,
    ) -> Result<Option<DirectoryUser>, UseCaseError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_an_email_and_sends_by_email() {
        let contact = Contact::parse(" Ana@Example.com ").unwrap();

        assert_eq!(contact.as_str(), "ana@example.com");
        assert_eq!(contact.channel(), Channel::Email);
    }

    #[test]
    fn parses_a_phone_and_sends_by_whatsapp() {
        let contact = Contact::parse("(14) 99999-9999").unwrap();

        assert_eq!(contact.as_str(), "+5514999999999");
        assert_eq!(contact.channel(), Channel::WhatsApp);
    }

    #[test]
    fn rejects_invalid_contacts() {
        assert!(Contact::parse("ana@").is_err());
        assert!(Contact::parse("abc").is_err());
    }

    #[test]
    fn debug_hides_the_email_and_the_phone() {
        let user = DirectoryUser {
            id: Uuid::now_v7(),
            email: Email::new("ana@example.com").unwrap(),
            phone: Phone::new("(14) 99999-9999").unwrap(),
            confirmed: true,
        };

        let output = format!("{user:?}");

        assert!(output.contains(&user.id.to_string()));
        assert!(!output.contains("ana@example.com"));
        assert!(!output.contains("99999"));
    }
}
