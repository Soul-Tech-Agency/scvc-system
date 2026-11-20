use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Email,
    #[serde(rename = "whatsapp")]
    WhatsApp,
}

text_enum!(Channel, "channel", "Canal inválido.", {
    Email => "email",
    WhatsApp => "whatsapp",
});

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;
    use crate::error::DomainError;

    fn all() -> [(Channel, &'static str); 2] {
        [(Channel::Email, "email"), (Channel::WhatsApp, "whatsapp")]
    }

    #[test]
    fn as_str_gives_the_stored_text() {
        for (value, text) in all() {
            assert_eq!(value.as_str(), text);
        }
    }

    #[test]
    fn parses_every_stored_text() {
        for (value, text) in all() {
            assert_eq!(Channel::from_str(text).ok(), Some(value));
        }
    }

    #[test]
    fn serializes_as_the_stored_text() {
        for (value, text) in all() {
            assert_eq!(
                serde_json::to_value(value).ok(),
                Some(serde_json::json!(text))
            );
        }
    }

    #[test]
    fn rejects_unknown_text() {
        assert!(matches!(
            Channel::from_str("unknown"),
            Err(DomainError::Invalid {
                field: "channel",
                ..
            })
        ));
    }
}
