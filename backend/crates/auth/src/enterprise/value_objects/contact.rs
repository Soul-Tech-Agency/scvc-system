use shared_kernel::DomainError;
use shared_kernel::value_objects::{Channel, Email, Phone};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Contact {
    Email(Email),
    Phone(Phone),
}

impl Contact {
    pub fn parse(input: &str) -> Result<Self, DomainError> {
        let contact = if input.contains('@') {
            Email::new(input).map(Contact::Email)
        } else {
            Phone::new(input).map(Contact::Phone)
        };

        contact.map_err(|_| DomainError::Invalid {
            field: "contact",
            message: "Informe um e-mail ou telefone válido.".to_string(),
        })
    }

    pub fn channel(&self) -> Channel {
        match self {
            Contact::Email(_) => Channel::Email,
            Contact::Phone(_) => Channel::WhatsApp,
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Contact::Email(email) => email.as_str(),
            Contact::Phone(phone) => phone.as_str(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_input_with_an_at_sign_is_a_normalized_email_sent_by_email() {
        let contact = Contact::parse("  Ana@Example.com ").unwrap();

        assert_eq!(
            contact,
            Contact::Email(Email::new("ana@example.com").unwrap())
        );
        assert_eq!(contact.channel(), Channel::Email);
        assert_eq!(contact.as_str(), "ana@example.com");
    }

    #[test]
    fn a_masked_phone_is_normalized_and_sent_by_whatsapp() {
        let contact = Contact::parse("(14) 99999-9999").unwrap();

        assert_eq!(contact.as_str(), "+5514999999999");
        assert_eq!(contact.channel(), Channel::WhatsApp);
    }

    #[test]
    fn rejects_an_invalid_contact_on_the_contact_field() {
        for input in ["ana@", "123", "", "ana\u{0}@example.com"] {
            match Contact::parse(input) {
                Err(DomainError::Invalid { field, message }) => {
                    assert_eq!(field, "contact");
                    assert_eq!(message, "Informe um e-mail ou telefone válido.");
                }
                other => panic!("expected an invalid contact for {input:?}, got {other:?}"),
            }
        }
    }
}
