use shared_kernel::DomainError;

pub const MAX_LENGTH: usize = 200;

pub struct TextRules {
    pub field: &'static str,
    pub max: usize,
    pub missing: &'static str,
    pub invalid: &'static str,
    pub too_long: &'static str,
}

pub const NAME: TextRules = TextRules {
    field: "name",
    max: MAX_LENGTH,
    missing: "Informe o nome.",
    invalid: "O nome tem caracteres inválidos.",
    too_long: "O nome deve ter no máximo 200 caracteres.",
};

pub const LEGAL_NAME: TextRules = TextRules {
    field: "legal_name",
    max: 60,
    missing: "Informe a razão social ou o nome do produtor.",
    invalid: "A razão social tem caracteres inválidos.",
    too_long: "A razão social deve ter no máximo 60 caracteres, o limite da NF-e.",
};

pub const TRADE_NAME: TextRules = TextRules {
    field: "trade_name",
    max: 60,
    missing: "Informe o nome fantasia.",
    invalid: "O nome fantasia tem caracteres inválidos.",
    too_long: "O nome fantasia deve ter no máximo 60 caracteres, o limite da NF-e.",
};

pub const NATURE: TextRules = TextRules {
    field: "nature",
    max: 60,
    missing: "Informe a natureza da operação.",
    invalid: "A natureza da operação tem caracteres inválidos.",
    too_long: "A natureza da operação deve ter no máximo 60 caracteres, o limite da NF-e.",
};

pub const ADDITIONAL_INFO_LENGTH: usize = 5_000;

pub const ADDITIONAL_INFO: TextRules = TextRules {
    field: "additional_info",
    max: ADDITIONAL_INFO_LENGTH,
    missing: "Informe as informações complementares.",
    invalid: "As informações complementares têm caracteres inválidos.",
    too_long: "As informações complementares devem ter no máximo 5.000 caracteres, o limite da NF-e.",
};

pub const ISSUER_NAME: TextRules = TextRules {
    field: "issuer_name",
    max: MAX_LENGTH,
    missing: "Informe o nome de quem emitiu a nota.",
    invalid: "O nome de quem emitiu tem caracteres inválidos.",
    too_long: "O nome de quem emitiu deve ter no máximo 200 caracteres.",
};

pub const NUMBER: TextRules = TextRules {
    field: "number",
    max: MAX_LENGTH,
    missing: "Informe o número da nota.",
    invalid: "O número da nota tem caracteres inválidos.",
    too_long: "O número da nota deve ter no máximo 200 caracteres.",
};

pub const SERIES: TextRules = TextRules {
    field: "series",
    max: MAX_LENGTH,
    missing: "Informe a série.",
    invalid: "A série tem caracteres inválidos.",
    too_long: "A série deve ter no máximo 200 caracteres.",
};

pub const REASON: TextRules = TextRules {
    field: "reason",
    max: 255,
    missing: "Informe o motivo do cancelamento.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter de 15 a 255 caracteres.",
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
        if text.chars().count() > self.max {
            return Err(self.error(self.too_long));
        }
        Ok(Some(text.to_string()))
    }

    pub fn required(&self, input: &str) -> Result<String, DomainError> {
        self.optional(Some(input))?
            .ok_or_else(|| self.error(self.missing))
    }
}

/// A CPF or CNPJ with its dots, as people read it.
pub fn formatted_document(value: &str) -> String {
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return value.to_string();
    }
    match value.len() {
        14 => format!(
            "{}.{}.{}/{}-{}",
            &value[..2],
            &value[2..5],
            &value[5..8],
            &value[8..12],
            &value[12..]
        ),
        11 => format!(
            "{}.{}.{}-{}",
            &value[..3],
            &value[3..6],
            &value[6..9],
            &value[9..]
        ),
        _ => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message_of(result: Result<String, DomainError>) -> String {
        match result {
            Err(DomainError::Invalid { message, .. }) => message,
            other => panic!("expected an invalid text, got {other:?}"),
        }
    }

    #[test]
    fn trims_the_text() {
        assert_eq!(NAME.required("  Cooperativa \t").unwrap(), "Cooperativa");
    }

    #[test]
    fn rejects_a_blank_required_text() {
        assert_eq!(message_of(NAME.required("   ")), "Informe o nome.");
    }

    #[test]
    fn rejects_control_characters() {
        assert_eq!(
            message_of(NAME.required("Coop\nerativa")),
            "O nome tem caracteres inválidos."
        );
    }

    #[test]
    fn counts_characters_not_bytes_up_to_the_limit() {
        assert_eq!(NAME.required(&"ç".repeat(200)).unwrap(), "ç".repeat(200));
        assert_eq!(
            message_of(NAME.required(&"a".repeat(201))),
            "O nome deve ter no máximo 200 caracteres."
        );
    }

    #[test]
    fn the_nfe_limit_of_sixty_characters_applies_to_names_on_the_note() {
        assert!(LEGAL_NAME.required(&"a".repeat(60)).is_ok());
        assert!(LEGAL_NAME.required(&"a".repeat(61)).is_err());
        assert!(NATURE.required(&"a".repeat(61)).is_err());
    }

    #[test]
    fn the_additional_information_has_the_nfe_limit_of_five_thousand_characters() {
        assert!(
            ADDITIONAL_INFO
                .optional(Some(&"ç".repeat(5_000)))
                .unwrap()
                .is_some()
        );
        assert_eq!(
            message_of(ADDITIONAL_INFO.required(&"a".repeat(5_001))),
            "As informações complementares devem ter no máximo 5.000 caracteres, o limite da NF-e."
        );
    }

    #[test]
    fn a_blank_optional_text_is_none() {
        assert_eq!(TRADE_NAME.optional(Some("  ")).unwrap(), None);
        assert_eq!(TRADE_NAME.optional(None).unwrap(), None);
    }
}
