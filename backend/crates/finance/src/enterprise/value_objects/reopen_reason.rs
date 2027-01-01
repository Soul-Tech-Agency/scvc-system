use shared_kernel::DomainError;

use crate::enterprise::value_objects::text::is_hidden;

const MIN_CHARS: usize = 10;
/// A technical ceiling, never shown as a limit of the field.
const CEILING: usize = 5_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReopenReason(String);

impl ReopenReason {
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        let trimmed = text.trim();
        let length = trimmed.chars().count();
        let refused = |message: &str| {
            Err(DomainError::Invalid {
                field: "reason",
                message: message.to_string(),
            })
        };
        if length < MIN_CHARS {
            return refused("O motivo precisa ter pelo menos 10 caracteres.");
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
        match ReopenReason::parse(text).unwrap_err() {
            DomainError::Invalid { field, message } => {
                assert_eq!(field, "reason");
                message
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn keeps_the_trimmed_reason() {
        let reason = ReopenReason::parse("  Nota de outubro chegou atrasada.  ").unwrap();
        assert_eq!(reason.as_str(), "Nota de outubro chegou atrasada.");
    }

    #[test]
    fn accepts_from_10_to_5_000_characters() {
        assert!(ReopenReason::parse(&"á".repeat(10)).is_ok());
        assert!(ReopenReason::parse(&"á".repeat(5_000)).is_ok());
    }

    #[test]
    fn refuses_fewer_than_10_or_more_than_5_000_characters_after_trimming() {
        for text in ["curto", "   nove car  "] {
            assert_eq!(
                message(text),
                "O motivo precisa ter pelo menos 10 caracteres."
            );
        }
        assert_eq!(
            message(&"a".repeat(5_001)),
            "O motivo é grande demais para guardar."
        );
    }

    #[test]
    fn refuses_line_breaks_control_and_format_characters() {
        for text in [
            "Nota de outubro\nchegou",
            "Nota de outubro\u{0007} atrasada",
            "Nota de outubro \u{202E}atrasada",
            "Nota de outubro\u{2028}atrasada",
            "Nota de outubro\u{2029}atrasada",
        ] {
            assert_eq!(message(text), "O motivo tem caracteres inválidos.");
        }
    }
}
