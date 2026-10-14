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
    use super::*;

    text_enum_tests!(Channel);

    #[test]
    fn whatsapp_is_stored_without_underscore() {
        assert_eq!(Channel::WhatsApp.as_str(), "whatsapp");
        assert_eq!(
            serde_json::to_value(Channel::WhatsApp).unwrap(),
            serde_json::json!("whatsapp")
        );
    }
}
