use shared_kernel::DomainError;

use crate::enterprise::value_objects::offset_reason::{
    REASON_MIN_CHARS, is_reason_forbidden, is_reason_space,
};

/// A technical ceiling against abuse, never shown as a limit of the field.
const CEILING: usize = 10_000;

/// Why a contract typed by mistake was removed: any text, with line breaks, trimmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalReason(String);

impl RemovalReason {
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        let refused = |message: &str| {
            Err(DomainError::Invalid {
                field: "reason",
                message: message.to_string(),
            })
        };
        let trimmed = text.trim_matches(is_reason_space);
        if trimmed
            .chars()
            .any(|c| is_reason_forbidden(c) && !matches!(c, '\n' | '\r' | '\t'))
        {
            return refused("O motivo tem caracteres inválidos.");
        }
        let length = trimmed.chars().count();
        if length < REASON_MIN_CHARS {
            return refused("Informe o motivo, com pelo menos 10 caracteres.");
        }
        if length > CEILING {
            return refused("O motivo é grande demais para guardar.");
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
        match RemovalReason::parse(text).unwrap_err() {
            DomainError::Invalid { field, message } => {
                assert_eq!(field, "reason");
                message
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn keeps_the_trimmed_reason_with_its_line_breaks() {
        let reason =
            RemovalReason::parse("  Digitado duas vezes.\nFica o 901/2026.\u{a0}").unwrap();
        assert_eq!(reason.as_str(), "Digitado duas vezes.\nFica o 901/2026.");
        for length in [10, 10_000] {
            assert!(RemovalReason::parse(&"á".repeat(length)).is_ok());
        }
    }

    #[test]
    fn refuses_a_short_a_huge_or_a_broken_reason() {
        for text in ["", "   ", "   nove car  "] {
            assert_eq!(
                message(text),
                "Informe o motivo, com pelo menos 10 caracteres."
            );
        }
        assert_eq!(
            message(&"a".repeat(10_001)),
            "O motivo é grande demais para guardar."
        );
        assert_eq!(
            message("Digitado \u{202E}duas vezes"),
            "O motivo tem caracteres inválidos."
        );
    }
}
