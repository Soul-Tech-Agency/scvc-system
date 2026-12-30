use shared_kernel::DomainError;

const MIN_LENGTH: usize = 3;
/// The most characters a reason takes. Never shown to who types; only the refusal says it.
pub const REASON_MAX_CHARS: usize = 10_000;
/// A correction's reason stays at 500 until every version that may come back reads a longer one.
const CORRECTION_MAX_CHARS: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason(String);

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "reason",
        message: message.to_string(),
    }
}

fn allowed(character: char) -> bool {
    !character.is_control() || matches!(character, '\n' | '\r' | '\t')
}

impl Reason {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let reason = Self::stored(input)?;
        if reason.0.chars().count() > CORRECTION_MAX_CHARS {
            return Err(invalid(
                "O motivo da correção deve ter no máximo 500 caracteres.",
            ));
        }
        Ok(reason)
    }

    /// The reason of a correction already saved, also by a newer version with a longer text.
    pub fn stored(input: &str) -> Result<Self, DomainError> {
        Self::named(input, "motivo da correção")
    }

    /// Any other reason: to mark a ticket "Não lançar", to undo it, to remove a ticket, to accept
    /// or refuse a change made at the scale.
    pub fn of_mark(input: &str) -> Result<Self, DomainError> {
        Self::named(input, "motivo")
    }

    fn named(input: &str, name: &str) -> Result<Self, DomainError> {
        let text = input.trim();
        if text.is_empty() {
            return Err(invalid(&format!("Informe o {name}.")));
        }
        if !text.chars().all(allowed) {
            return Err(invalid(&format!("O {name} tem caracteres inválidos.")));
        }
        let length = text.chars().count();
        if length < MIN_LENGTH {
            return Err(invalid(&format!(
                "O {name} deve ter pelo menos 3 caracteres."
            )));
        }
        if length > REASON_MAX_CHARS {
            return Err(invalid(&format!(
                "O {name} deve ter no máximo 10.000 caracteres."
            )));
        }
        Ok(Self(text.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message_of(input: &str) -> String {
        match Reason::new(input) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "reason");
                message
            }
            other => panic!("expected an invalid reason, got {other:?}"),
        }
    }

    #[test]
    fn keeps_the_trimmed_text() {
        assert_eq!(
            Reason::new("  Placa digitada errada  ").unwrap().as_str(),
            "Placa digitada errada"
        );
    }

    #[test]
    fn requires_three_to_five_hundred_characters_after_trimming() {
        assert_eq!(message_of("   "), "Informe o motivo da correção.");
        assert_eq!(
            message_of("  ab  "),
            "O motivo da correção deve ter pelo menos 3 caracteres."
        );
        assert!(Reason::new("abc").is_ok());
        assert!(Reason::new(&"é".repeat(500)).is_ok());
        assert_eq!(
            message_of(&"a".repeat(501)),
            "O motivo da correção deve ter no máximo 500 caracteres."
        );
    }

    #[test]
    fn the_other_reasons_and_a_stored_one_take_ten_thousand_characters() {
        let longest = "é".repeat(REASON_MAX_CHARS);
        assert!(Reason::of_mark(&longest).is_ok());
        assert!(Reason::stored(&longest).is_ok());
        match Reason::of_mark(&format!("{longest}a")) {
            Err(DomainError::Invalid { message, .. }) => {
                assert_eq!(message, "O motivo deve ter no máximo 10.000 caracteres.");
            }
            other => panic!("expected an invalid reason, got {other:?}"),
        }
    }

    #[test]
    fn accepts_line_breaks_but_no_other_control_character() {
        assert!(Reason::new("Placa errada.\nConferida no documento.").is_ok());
        assert_eq!(
            message_of("Placa\u{0}errada"),
            "O motivo da correção tem caracteres inválidos."
        );
    }
}
