use shared_kernel::DomainError;

const MAX_LENGTH: usize = 200;

pub struct TextRules {
    pub field: &'static str,
    pub missing: &'static str,
    pub invalid: &'static str,
    pub too_long: &'static str,
}

pub const NAME: TextRules = TextRules {
    field: "name",
    missing: "Informe o nome.",
    invalid: "O nome tem caracteres inválidos.",
    too_long: "O nome deve ter no máximo 200 caracteres.",
};

pub const EXTERNAL_ID: TextRules = TextRules {
    field: "external_id",
    missing: "Informe o ID do ticket na balança.",
    invalid: "O ID do ticket na balança tem caracteres inválidos.",
    too_long: "O ID do ticket na balança deve ter no máximo 200 caracteres.",
};

pub const EVENT_ID: TextRules = TextRules {
    field: "event_id",
    missing: "Informe o ID do evento da balança.",
    invalid: "O ID do evento da balança tem caracteres inválidos.",
    too_long: "O ID do evento da balança deve ter no máximo 200 caracteres.",
};

pub const SCALE_CODE: TextRules = TextRules {
    field: "scale_code",
    missing: "Informe o código do ticket.",
    invalid: "O código do ticket tem caracteres inválidos.",
    too_long: "O código do ticket deve ter no máximo 200 caracteres.",
};

pub const PRODUCT_CODE: TextRules = TextRules {
    field: "product.external_id",
    missing: "Informe o código do produto na balança.",
    invalid: "O código do produto tem caracteres inválidos.",
    too_long: "O código do produto deve ter no máximo 200 caracteres.",
};

pub const PRODUCT_NAME: TextRules = TextRules {
    field: "product.name",
    missing: "Informe o nome do produto.",
    invalid: "O nome do produto tem caracteres inválidos.",
    too_long: "O nome do produto deve ter no máximo 200 caracteres.",
};

pub const PARTICIPANT_CODE: TextRules = TextRules {
    field: "participants.external_id",
    missing: "Informe o código do participante na balança.",
    invalid: "O código do participante tem caracteres inválidos.",
    too_long: "O código do participante deve ter no máximo 200 caracteres.",
};

pub const PARTICIPANT_NAME: TextRules = TextRules {
    field: "participants.name",
    missing: "Informe o nome do participante.",
    invalid: "O nome do participante tem caracteres inválidos.",
    too_long: "O nome do participante deve ter no máximo 200 caracteres.",
};

pub const DISCOUNT_CODE: TextRules = TextRules {
    field: "discounts.external_id",
    missing: "Informe o código do desconto na balança.",
    invalid: "O código do desconto tem caracteres inválidos.",
    too_long: "O código do desconto deve ter no máximo 200 caracteres.",
};

pub const DISCOUNT_NAME: TextRules = TextRules {
    field: "discounts.name",
    missing: "Informe o nome do desconto.",
    invalid: "O nome do desconto tem caracteres inválidos.",
    too_long: "O nome do desconto deve ter no máximo 200 caracteres.",
};

pub const SEARCH: TextRules = TextRules {
    field: "search",
    missing: "Informe o que buscar.",
    invalid: "A busca tem caracteres inválidos.",
    too_long: "A busca deve ter no máximo 200 caracteres.",
};

impl TextRules {
    fn invalid(&self, message: &str) -> DomainError {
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
            return Err(self.invalid(self.invalid));
        }
        if text.chars().count() > MAX_LENGTH {
            return Err(self.invalid(self.too_long));
        }
        Ok(Some(text.to_string()))
    }

    pub fn required(&self, input: &str) -> Result<String, DomainError> {
        self.optional(Some(input))?
            .ok_or_else(|| self.invalid(self.missing))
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
    fn trims_the_text() {
        assert_eq!(
            NAME.required("  Balança da matriz \t").unwrap(),
            "Balança da matriz"
        );
    }

    #[test]
    fn rejects_a_blank_required_text() {
        assert_eq!(message_of(NAME.required("   ")), "Informe o nome.");
    }

    #[test]
    fn rejects_control_characters() {
        assert_eq!(
            message_of(NAME.required("Balança\nmatriz")),
            "O nome tem caracteres inválidos."
        );
    }

    #[test]
    fn accepts_two_hundred_characters_and_rejects_more() {
        assert!(NAME.required(&"ã".repeat(200)).is_ok());
        assert_eq!(
            message_of(NAME.required(&"a".repeat(201))),
            "O nome deve ter no máximo 200 caracteres."
        );
    }

    #[test]
    fn a_blank_optional_text_is_none() {
        assert_eq!(SEARCH.optional(Some("  ")).unwrap(), None);
        assert_eq!(SEARCH.optional(None).unwrap(), None);
    }
}
