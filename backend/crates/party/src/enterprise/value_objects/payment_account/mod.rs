pub mod bank_account;
pub mod holder;
pub mod method;
pub mod pix_key;

use shared_kernel::DomainError;

const MAX_TEXT_LENGTH: usize = 200;
/// What a saved note may hold, longer than what can be written today.
const STORED_NOTES_LENGTH: usize = 10_000;

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn text(value: &str, field: &'static str, label: &str) -> Result<String, DomainError> {
    bounded(value, field, label, MAX_TEXT_LENGTH)
}

fn bounded(
    value: &str,
    field: &'static str,
    label: &str,
    max: usize,
) -> Result<String, DomainError> {
    let value = value.trim();

    if value.chars().any(char::is_control) {
        return Err(invalid(
            field,
            &format!("{label} tem caracteres inválidos."),
        ));
    }
    if value.chars().count() > max {
        return Err(invalid(
            field,
            &format!("{label} deve ter no máximo {max} caracteres."),
        ));
    }
    Ok(value.to_string())
}

fn required(
    value: &str,
    field: &'static str,
    label: &str,
    missing: &str,
) -> Result<String, DomainError> {
    let value = text(value, field, label)?;
    if value.is_empty() {
        return Err(invalid(field, missing));
    }
    Ok(value)
}

pub fn notes(input: Option<&str>) -> Result<Option<String>, DomainError> {
    notes_up_to(input, MAX_TEXT_LENGTH)
}

/// Reads a saved note, also one a newer version wrote.
pub fn stored_notes(input: Option<&str>) -> Result<Option<String>, DomainError> {
    notes_up_to(input, STORED_NOTES_LENGTH)
}

fn notes_up_to(input: Option<&str>, max: usize) -> Result<Option<String>, DomainError> {
    let Some(value) = input else {
        return Ok(None);
    };
    let value = bounded(value, "notes", "O texto das observações", max)?;
    Ok((!value.is_empty()).then_some(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message_of(result: Result<Option<String>, DomainError>) -> String {
        match result {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "notes");
                message
            }
            other => panic!("expected invalid notes, got {other:?}"),
        }
    }

    #[test]
    fn notes_are_trimmed_and_a_blank_note_is_none() {
        assert_eq!(
            notes(Some("  o boleto chega por e-mail ")).unwrap(),
            Some("o boleto chega por e-mail".to_string())
        );
        assert_eq!(notes(Some("   ")).unwrap(), None);
        assert_eq!(notes(None).unwrap(), None);
    }

    #[test]
    fn notes_refuse_a_control_character() {
        assert_eq!(
            message_of(notes(Some("linha\nquebrada"))),
            "O texto das observações tem caracteres inválidos."
        );
    }

    #[test]
    fn notes_accept_two_hundred_characters_and_refuse_more() {
        assert!(notes(Some(&"ã".repeat(200))).is_ok());
        assert_eq!(
            message_of(notes(Some(&"a".repeat(201)))),
            "O texto das observações deve ter no máximo 200 caracteres."
        );
    }

    #[test]
    fn a_required_text_is_refused_when_blank_with_its_own_message() {
        assert!(matches!(
            required(" ", "branch", "A agência", "Informe a agência."),
            Err(DomainError::Invalid { field: "branch", message }) if message == "Informe a agência."
        ));
    }
}
