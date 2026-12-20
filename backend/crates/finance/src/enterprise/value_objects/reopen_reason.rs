use shared_kernel::DomainError;

use crate::enterprise::statement::ofx::fields::is_hidden;

pub const MIN_CHARS: usize = 10;
pub const MAX_CHARS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReopenReason(String);

impl ReopenReason {
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        let trimmed = text.trim();
        let length = trimmed.chars().count();
        if !(MIN_CHARS..=MAX_CHARS).contains(&length) {
            return Err(DomainError::Invalid {
                field: "reason",
                message: "O motivo precisa ter de 10 a 200 caracteres.".to_string(),
            });
        }
        if trimmed.chars().any(is_hidden) {
            return Err(DomainError::Invalid {
                field: "reason",
                message: "O motivo tem caracteres inválidos.".to_string(),
            });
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
    fn accepts_exactly_10_and_200_characters() {
        assert!(ReopenReason::parse(&"á".repeat(10)).is_ok());
        assert!(ReopenReason::parse(&"á".repeat(200)).is_ok());
    }

    #[test]
    fn refuses_fewer_than_10_or_more_than_200_characters_after_trimming() {
        for text in ["curto", "   nove car  ", &"a".repeat(201)] {
            assert_eq!(
                message(text),
                "O motivo precisa ter de 10 a 200 caracteres."
            );
        }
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
