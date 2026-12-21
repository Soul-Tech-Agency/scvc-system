use shared_kernel::DomainError;

use super::phones::is_format;

const MAX_LENGTH: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitName(String);

impl UnitName {
    pub fn new(input: &str) -> Result<Option<Self>, DomainError> {
        let value = input.trim();
        if value.is_empty() {
            return Ok(None);
        }
        if value
            .chars()
            .any(|character| character.is_control() || is_format(character))
        {
            return Err(invalid("O nome da unidade tem caracteres inválidos."));
        }
        if value.chars().count() > MAX_LENGTH {
            return Err(invalid(
                "O nome da unidade deve ter entre 1 e 200 caracteres.",
            ));
        }
        Ok(Some(Self(value.to_string())))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "unit_name",
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message_of(input: &str) -> String {
        match UnitName::new(input) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "unit_name");
                message
            }
            other => panic!("expected an invalid unit name, got {other:?}"),
        }
    }

    #[test]
    fn trims_the_name() {
        assert_eq!(
            UnitName::new("  Fazenda A \t").unwrap().unwrap().as_str(),
            "Fazenda A"
        );
    }

    #[test]
    fn a_blank_name_is_none() {
        assert_eq!(UnitName::new(" \n ").unwrap(), None);
    }

    #[test]
    fn rejects_a_control_character_inside_the_name() {
        assert_eq!(
            message_of("Fazenda\nA"),
            "O nome da unidade tem caracteres inválidos."
        );
    }

    #[test]
    fn rejects_an_invisible_format_character() {
        assert_eq!(
            message_of("Unidade\u{202E}Norte"),
            "O nome da unidade tem caracteres inválidos."
        );
        assert_eq!(
            message_of("Unidade\u{200B}"),
            "O nome da unidade tem caracteres inválidos."
        );
    }

    #[test]
    fn accepts_two_hundred_characters_after_trimming() {
        let name = format!("  {}  ", "ã".repeat(200));

        assert_eq!(
            UnitName::new(&name).unwrap().unwrap().as_str(),
            "ã".repeat(200)
        );
    }

    #[test]
    fn rejects_more_than_two_hundred_characters() {
        assert_eq!(
            message_of(&"a".repeat(201)),
            "O nome da unidade deve ter entre 1 e 200 caracteres."
        );
    }
}
