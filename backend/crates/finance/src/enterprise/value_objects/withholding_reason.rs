use shared_kernel::DomainError;

use crate::enterprise::value_objects::text::is_hidden;

const MIN_CHARS: usize = 10;
/// A technical ceiling against abuse, never shown as a limit of the field.
const CEILING: usize = 5_000;

/// Why a tax left a purchase, or why its rate changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithholdingReason(String);

impl WithholdingReason {
    pub fn parse(field: &'static str, text: &str) -> Result<Self, DomainError> {
        let refused = |message: &str| {
            Err(DomainError::Invalid {
                field,
                message: message.to_string(),
            })
        };
        let trimmed = text.trim();
        let length = trimmed.chars().count();
        if length < MIN_CHARS {
            return refused("Escreva o motivo com pelo menos 10 caracteres.");
        }
        if length > CEILING {
            return refused("O motivo é grande demais para guardar.");
        }
        if trimmed.chars().any(is_hidden) {
            return refused("O motivo tem caracteres inválidos.");
        }
        Ok(Self(trimmed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(text: &str) -> String {
        match WithholdingReason::parse("rate_reason", text).unwrap_err() {
            DomainError::Invalid { field, message } => {
                assert_eq!(field, "rate_reason");
                message
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn keeps_the_trimmed_reason_up_to_the_ceiling() {
        let reason = WithholdingReason::parse("rate_reason", "  Nova lei do Funrural  ").unwrap();
        assert_eq!(reason.as_str(), "Nova lei do Funrural");
        for length in [10, 5_000] {
            assert!(WithholdingReason::parse("rate_reason", &"á".repeat(length)).is_ok());
        }
    }

    #[test]
    fn refuses_fewer_than_10_characters_more_than_the_ceiling_and_hidden_ones() {
        for text in ["curto", "   nove car  "] {
            assert_eq!(
                message(text),
                "Escreva o motivo com pelo menos 10 caracteres."
            );
        }
        assert_eq!(
            message(&"a".repeat(5_001)),
            "O motivo é grande demais para guardar."
        );
        assert_eq!(
            message("Nova lei\ndo Funrural"),
            "O motivo tem caracteres inválidos."
        );
    }
}
