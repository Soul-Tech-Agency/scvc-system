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

    pub fn of_channel(channel: Channel, value: &str) -> Result<Self, DomainError> {
        match channel {
            Channel::Email => Email::new(value).map(Contact::Email),
            Channel::WhatsApp => Phone::new(value).map(Contact::Phone),
        }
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
    fn an_email_goes_by_email_and_a_phone_by_whatsapp() {
        let email = Contact::parse("ana@example.com").unwrap();
        let phone = Contact::parse("(14) 99999-9999").unwrap();

        assert_eq!(email.channel(), Channel::Email);
        assert_eq!(email.as_str(), "ana@example.com");
        assert_eq!(phone.channel(), Channel::WhatsApp);
        assert_eq!(phone.as_str(), "+5514999999999");
    }

    #[test]
    fn of_channel_normalizes_the_value_with_the_kernel_value_object_of_the_channel() {
        assert_eq!(
            Contact::of_channel(Channel::Email, " Nova@Example.com ").unwrap(),
            Contact::Email(Email::new("nova@example.com").unwrap())
        );
        assert_eq!(
            Contact::of_channel(Channel::WhatsApp, "(14) 97777-6666").unwrap(),
            Contact::Phone(Phone::new("+5514977776666").unwrap())
        );
    }

    #[test]
    fn of_channel_rejects_a_value_of_the_other_kind_on_its_own_field() {
        assert!(matches!(
            Contact::of_channel(Channel::Email, "(14) 97777-6666"),
            Err(DomainError::Invalid { field: "email", .. })
        ));
        assert!(matches!(
            Contact::of_channel(Channel::WhatsApp, "nova@example.com"),
            Err(DomainError::Invalid { field: "phone", .. })
        ));
    }

    #[test]
    fn an_input_with_at_sign_is_a_normalized_email() {
        assert_eq!(
            Contact::parse("  Ana@Example.com ").unwrap(),
            Contact::Email(Email::new("ana@example.com").unwrap())
        );
    }

    #[test]
    fn a_masked_phone_is_normalized() {
        assert_eq!(
            Contact::parse("(14) 99999-9999").unwrap(),
            Contact::Phone(Phone::new("+5514999999999").unwrap())
        );
    }

    #[test]
    fn rejects_an_invalid_email_on_the_contact_field() {
        assert!(matches!(
            Contact::parse("ana@"),
            Err(DomainError::Invalid {
                field: "contact",
                ..
            })
        ));
    }

    #[test]
    fn rejects_an_invalid_phone_on_the_contact_field() {
        assert!(matches!(
            Contact::parse("123"),
            Err(DomainError::Invalid {
                field: "contact",
                ..
            })
        ));
    }

    #[test]
    fn a_phone_with_country_code_and_mask_is_normalized() {
        assert_eq!(
            Contact::parse("+55 (14) 99999-9999").unwrap(),
            Contact::Phone(Phone::new("+5514999999999").unwrap())
        );
    }

    #[test]
    fn an_empty_input_is_an_invalid_contact() {
        for input in ["", "   "] {
            assert!(matches!(
                Contact::parse(input),
                Err(DomainError::Invalid {
                    field: "contact",
                    ..
                })
            ));
        }
    }

    #[test]
    fn the_message_is_in_portuguese() {
        match Contact::parse("ana@") {
            Err(DomainError::Invalid { message, .. }) => {
                assert_eq!(message, "Informe um e-mail ou telefone válido.")
            }
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn any_input_with_an_at_sign_is_never_read_as_a_phone() {
        assert!(Contact::parse("14@99999999").is_err());
    }
}
