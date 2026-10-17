use shared_kernel::DomainError;
use shared_kernel::value_objects::Document;

use super::{invalid, text};

const FIELD: &str = "holder";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountHolder {
    name: String,
    document: Document,
}

impl AccountHolder {
    pub fn new(name: &str, document: &str) -> Result<Self, DomainError> {
        if name.trim().is_empty() || document.trim().is_empty() {
            return Err(invalid(FIELD, "Informe o nome e o CPF ou CNPJ do titular."));
        }

        let name = text(name, FIELD, "O nome do titular")?;
        let document = Document::new(document).map_err(|error| match error {
            DomainError::Invalid { message, .. } => invalid(FIELD, &message),
            other => other,
        })?;

        Ok(Self { name, document })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn document(&self) -> &Document {
        &self.document
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invalid_message(name: &str, document: &str) -> String {
        match AccountHolder::new(name, document) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "holder");
                message
            }
            other => panic!("expected an invalid holder, got {other:?}"),
        }
    }

    #[test]
    fn keeps_the_name_trimmed_and_the_document_without_punctuation() {
        let holder = AccountHolder::new(" Maria da Silva ", "111.444.777-35").unwrap();

        assert_eq!(holder.name(), "Maria da Silva");
        assert_eq!(holder.document().as_str(), "11144477735");
    }

    #[test]
    fn accepts_a_cnpj_as_the_document() {
        let holder = AccountHolder::new("Armazéns Boa Safra Ltda", "11.222.333/0001-81").unwrap();

        assert_eq!(holder.document().as_str(), "11222333000181");
        assert_eq!(
            invalid_message("Armazéns", "11.222.333/0001-80"),
            "CNPJ inválido."
        );
    }

    #[test]
    fn needs_both_the_name_and_the_document() {
        let message = "Informe o nome e o CPF ou CNPJ do titular.";
        assert_eq!(invalid_message("", "111.444.777-35"), message);
        assert_eq!(invalid_message("Maria", "  "), message);
    }

    #[test]
    fn checks_the_document() {
        assert_eq!(invalid_message("Maria", "111.444.777-36"), "CPF inválido.");
    }

    #[test]
    fn refuses_a_name_with_a_control_character_or_too_long() {
        assert_eq!(
            invalid_message("Ma\nria", "11144477735"),
            "O nome do titular tem caracteres inválidos."
        );
        assert_eq!(
            invalid_message(&"a".repeat(201), "11144477735"),
            "O nome do titular deve ter no máximo 200 caracteres."
        );
    }
}
