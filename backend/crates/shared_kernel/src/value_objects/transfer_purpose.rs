use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TransferPurpose {
    Purchase,
    Sale,
    Correction,
}

text_enum!(TransferPurpose, "transfer_purpose", "Finalidade da transferência inválida.", {
    Purchase => "purchase",
    Sale => "sale",
    Correction => "correction",
});

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;
    use crate::error::DomainError;

    fn all() -> [(TransferPurpose, &'static str); 3] {
        [
            (TransferPurpose::Purchase, "purchase"),
            (TransferPurpose::Sale, "sale"),
            (TransferPurpose::Correction, "correction"),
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
            assert_eq!(TransferPurpose::from_str(text).ok(), Some(value));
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
            TransferPurpose::from_str("unknown"),
            Err(DomainError::Invalid {
                field: "transfer_purpose",
                ..
            })
        ));
    }

    #[test]
    fn deserializes_from_the_stored_text() {
        for (value, text) in all() {
            assert_eq!(
                serde_json::from_value::<TransferPurpose>(serde_json::json!(text)).ok(),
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

    #[cfg(feature = "http")]
    #[test]
    fn schema_lists_the_stored_texts() {
        use utoipa::PartialSchema;

        let schema = serde_json::to_value(TransferPurpose::schema()).ok();

        assert_eq!(
            schema.as_ref().and_then(|s| s.get("enum")),
            Some(&serde_json::json!(["purchase", "sale", "correction"]))
        );
    }
}
