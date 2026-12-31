use shared_kernel::DomainError;

const LIMIT: usize = 200;
const LONG_LENGTH: usize = 10_000;

pub struct TextRules {
    pub field: &'static str,
    pub missing: &'static str,
    pub invalid: &'static str,
    pub too_long: &'static str,
}

pub const PROPERTY_NAME: TextRules = TextRules {
    field: "name",
    missing: "Informe o nome da propriedade.",
    invalid: "O nome da propriedade tem caracteres inválidos.",
    too_long: "O nome da propriedade deve ter no máximo 200 caracteres.",
};

pub const FIELD_NAME: TextRules = TextRules {
    field: "name",
    missing: "Informe o nome do talhão.",
    invalid: "O nome do talhão tem caracteres inválidos.",
    too_long: "O nome deve ter no máximo 200 caracteres.",
};

pub const CULTIVAR: TextRules = TextRules {
    field: "cultivar",
    missing: "Informe a cultivar.",
    invalid: "A cultivar tem caracteres inválidos.",
    too_long: "A cultivar deve ter no máximo 200 caracteres.",
};

pub const NOTES: TextRules = TextRules {
    field: "notes",
    missing: "Informe a observação.",
    invalid: "A observação tem caracteres inválidos.",
    too_long: "A observação deve ter no máximo 10.000 caracteres.",
};

pub const TICKET_CODE: TextRules = TextRules {
    field: "ticket_code",
    missing: "Informe o código do ticket.",
    invalid: "O código do ticket tem caracteres inválidos.",
    too_long: "O código do ticket deve ter no máximo 200 caracteres.",
};

pub const MACHINE_NAME: TextRules = TextRules {
    field: "name",
    missing: "Informe o nome da máquina.",
    invalid: "O nome da máquina tem caracteres inválidos.",
    too_long: "O nome da máquina deve ter no máximo 200 caracteres.",
};

pub const MACHINE_IDENTIFICATION: TextRules = TextRules {
    field: "identification",
    missing: "Informe a placa ou o número de série.",
    invalid: "A placa ou número de série tem caracteres inválidos.",
    too_long: "A placa ou número de série deve ter no máximo 200 caracteres.",
};

pub const SEARCH: TextRules = TextRules {
    field: "search",
    missing: "Informe o que buscar.",
    invalid: "A busca tem caracteres inválidos.",
    too_long: "A busca deve ter no máximo 200 caracteres.",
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
            LIMIT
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

    fn message_of(result: Result<String, DomainError>) -> String {
        match result {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "name");
                message
            }
            other => panic!("expected an invalid name, got {other:?}"),
        }
    }

    #[test]
    fn trims_and_refuses_blank_control_characters_and_more_than_200_characters() {
        assert_eq!(FIELD_NAME.required("  Talhão A ").unwrap(), "Talhão A");
        assert_eq!(
            message_of(FIELD_NAME.required("  ")),
            "Informe o nome do talhão."
        );
        assert_eq!(
            message_of(FIELD_NAME.required("Talhão\nA")),
            "O nome do talhão tem caracteres inválidos."
        );
        assert!(FIELD_NAME.required(&"á".repeat(200)).is_ok());
        assert_eq!(
            message_of(FIELD_NAME.required(&"á".repeat(201))),
            "O nome deve ter no máximo 200 caracteres."
        );
    }

    #[test]
    fn a_blank_optional_text_is_absent() {
        assert_eq!(CULTIVAR.optional(Some("   ")).unwrap(), None);
        assert_eq!(CULTIVAR.optional(None).unwrap(), None);
    }
}
