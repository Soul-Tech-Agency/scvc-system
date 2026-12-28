use shared_kernel::DomainError;

const MIN_LENGTH: usize = 3;
const MAX_LENGTH: usize = 500;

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
        Self::named(input, "motivo da correção")
    }

    /// The reason to mark a ticket "Não lançar" or to undo it (#150).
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
        if length > MAX_LENGTH {
            return Err(invalid(&format!(
                "O {name} deve ter no máximo 500 caracteres."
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
    fn accepts_line_breaks_but_no_other_control_character() {
        assert!(Reason::new("Placa errada.\nConferida no documento.").is_ok());
        assert_eq!(
            message_of("Placa\u{0}errada"),
            "O motivo da correção tem caracteres inválidos."
        );
    }
}
