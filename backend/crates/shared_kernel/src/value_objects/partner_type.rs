use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum PartnerType {
    Customer,
    Producer,
    Carrier,
    GrainMerchant,
    Driver,
}

text_enum!(PartnerType, "partner_type", "Tipo de parceiro inválido.", {
    Customer => "customer",
    Producer => "producer",
    Carrier => "carrier",
    GrainMerchant => "grain_merchant",
    Driver => "driver",
});

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;
    use crate::error::DomainError;

    fn all() -> [(PartnerType, &'static str); 5] {
        [
            (PartnerType::Customer, "customer"),
            (PartnerType::Producer, "producer"),
            (PartnerType::Carrier, "carrier"),
            (PartnerType::GrainMerchant, "grain_merchant"),
            (PartnerType::Driver, "driver"),
        ]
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
            assert_eq!(PartnerType::from_str(text).ok(), Some(value));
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
            PartnerType::from_str("unknown"),
            Err(DomainError::Invalid {
                field: "partner_type",
                ..
            })
        ));
    }

    #[test]
    fn deserializes_from_the_stored_text() {
        for (value, text) in all() {
            assert_eq!(
                serde_json::from_value::<PartnerType>(serde_json::json!(text)).ok(),
                Some(value)
            );
        }
    }

    #[test]
    fn display_gives_the_stored_text() {
        for (value, text) in all() {
            assert_eq!(value.to_string(), text);
        }
    }
}
