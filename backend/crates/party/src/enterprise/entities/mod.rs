pub mod company;
pub mod company_link;
pub mod company_logo;
pub mod company_purge_request;
pub mod contact_change;
pub mod member;
pub mod partner;
pub mod partner_document;
pub mod partner_documents;
pub mod partner_payment_account;
pub mod user;

use shared_kernel::DomainError;

const MAX_NAME_LENGTH: usize = 200;

fn required_name(input: &str) -> Result<String, DomainError> {
    let name = input.trim();
    let invalid = |message: &str| DomainError::Invalid {
        field: "name",
        message: message.to_string(),
    };

    if name.is_empty() {
        return Err(invalid("Informe o nome."));
    }
    if name.chars().any(char::is_control) {
        return Err(invalid("O nome tem caracteres inválidos."));
    }
    if name.chars().count() > MAX_NAME_LENGTH {
        return Err(invalid("O nome deve ter no máximo 200 caracteres."));
    }
    Ok(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message_of(input: &str) -> String {
        match required_name(input) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "name");
                message
            }
            other => panic!("expected an invalid name, got {other:?}"),
        }
    }

    #[test]
    fn rejects_a_nul_character() {
        assert_eq!(message_of("Ana\u{0}"), "O nome tem caracteres inválidos.");
    }

    #[test]
    fn rejects_a_line_break_inside_the_name() {
        assert_eq!(message_of("Ana\nSouza"), "O nome tem caracteres inválidos.");
    }

    #[test]
    fn surrounding_line_breaks_are_trimmed() {
        assert_eq!(required_name("\n Ana \t").unwrap(), "Ana");
    }

    #[test]
    fn accepts_two_hundred_characters_counted_as_characters_not_bytes() {
        let name = "ã".repeat(200);

        assert_eq!(required_name(&name).unwrap(), name);
    }

    #[test]
    fn rejects_more_than_two_hundred_characters() {
        assert_eq!(
            message_of(&"a".repeat(201)),
            "O nome deve ter no máximo 200 caracteres."
        );
    }
}
