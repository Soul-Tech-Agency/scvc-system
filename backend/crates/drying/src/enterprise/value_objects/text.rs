use shared_kernel::DomainError;

const MAX_LENGTH: usize = 200;
const LONG_LENGTH: usize = 10_000;

pub struct TextRules {
    pub field: &'static str,
    pub missing: &'static str,
    pub invalid: &'static str,
    pub too_long: &'static str,
}

pub const DRYER_NAME: TextRules = TextRules {
    field: "name",
    missing: "Informe o nome do secador.",
    invalid: "O nome tem caracteres inválidos.",
    too_long: "O nome deve ter no máximo 200 caracteres.",
};

pub const SILO_NAME: TextRules = TextRules {
    field: "name",
    missing: "Informe o nome do silo.",
    invalid: "O nome tem caracteres inválidos.",
    too_long: "O nome deve ter no máximo 200 caracteres.",
};

const fn temperature_name(field: &'static str) -> TextRules {
    TextRules {
        field,
        missing: "Informe o nome da temperatura.",
        invalid: "O nome da temperatura tem caracteres inválidos.",
        too_long: "O nome da temperatura deve ter no máximo 200 caracteres.",
    }
}

pub const TEMPERATURE_NAMES: [TextRules; 3] = [
    temperature_name("temperature_names.0"),
    temperature_name("temperature_names.1"),
    temperature_name("temperature_names.2"),
];

pub const HELPER_NAME: TextRules = TextRules {
    field: "helper_name",
    missing: "Informe o nome do ajudante.",
    invalid: "O nome do ajudante tem caracteres inválidos.",
    too_long: "O nome do ajudante deve ter no máximo 200 caracteres.",
};

pub const NOTES: TextRules = TextRules {
    field: "notes",
    missing: "Informe as observações.",
    invalid: "As observações têm caracteres inválidos.",
    too_long: "As observações devem ter no máximo 10.000 caracteres.",
};

impl TextRules {
    fn error(&self, message: &str) -> DomainError {
        DomainError::Invalid {
            field: self.field,
            message: message.to_string(),
        }
    }

    pub fn optional(&self, input: Option<&str>) -> Result<Option<String>, DomainError> {
        let Some(text) = input.map(str::trim).filter(|text| !text.is_empty()) else {
            return Ok(None);
        };
        if text.chars().any(char::is_control) {
            return Err(self.error(self.invalid));
        }
        let max = if self.field == "notes" {
            LONG_LENGTH
        } else {
            MAX_LENGTH
        };
        if text.chars().count() > max {
            return Err(self.error(self.too_long));
        }
        Ok(Some(text.to_string()))
    }

    pub fn required(&self, input: &str) -> Result<String, DomainError> {
        self.optional(Some(input))?
            .ok_or_else(|| self.error(self.missing))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message_of(rules: &TextRules, input: &str) -> (&'static str, String) {
        match rules.required(input) {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected an invalid text, got {other:?}"),
        }
    }

    #[test]
    fn trims_and_requires_the_text() {
        assert_eq!(DRYER_NAME.required("  Secador 1 ").unwrap(), "Secador 1");
        assert_eq!(
            message_of(&DRYER_NAME, "  "),
            ("name", "Informe o nome do secador.".to_string())
        );
        assert_eq!(
            message_of(&TEMPERATURE_NAMES[2], ""),
            (
                "temperature_names.2",
                "Informe o nome da temperatura.".to_string()
            )
        );
    }

    #[test]
    fn rejects_control_characters_and_more_than_two_hundred_characters() {
        assert_eq!(
            message_of(&HELPER_NAME, "João\nSilva").1,
            "O nome do ajudante tem caracteres inválidos."
        );
        assert!(NOTES.required(&"ã".repeat(200)).is_ok());
        assert_eq!(
            message_of(&NOTES, &"a".repeat(10_001)).1,
            "As observações devem ter no máximo 10.000 caracteres."
        );
    }

    #[test]
    fn a_blank_optional_text_is_none() {
        assert_eq!(HELPER_NAME.optional(Some("  ")).unwrap(), None);
        assert_eq!(HELPER_NAME.optional(None).unwrap(), None);
    }
}
