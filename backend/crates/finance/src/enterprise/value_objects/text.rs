use shared_kernel::DomainError;

const MAX_LENGTH: usize = 200;

pub fn is_hidden(character: char) -> bool {
    character.is_control()
        || matches!(
            u32::from(character),
            0x00AD
                | 0x0600..=0x0605
                | 0x061C
                | 0x06DD
                | 0x070F
                | 0x0890..=0x0891
                | 0x08E2
                | 0x180E
                | 0x200B..=0x200F
                | 0x2028..=0x202E
                | 0x2060..=0x2064
                | 0x2066..=0x206F
                | 0xFEFF
                | 0xFFF9..=0xFFFB
                | 0x110BD
                | 0x110CD
                | 0x13430..=0x1343F
                | 0x1BCA0..=0x1BCA3
                | 0x1D173..=0x1D17A
                | 0xE0001
                | 0xE0020..=0xE007F
        )
}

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

pub const DESCRIPTION: TextRules = TextRules {
    field: "description",
    missing: "Informe a descrição.",
    invalid: "A descrição tem caracteres inválidos.",
    too_long: "A descrição deve ter no máximo 200 caracteres.",
};

pub const NOTES: TextRules = TextRules {
    field: "notes",
    missing: "Informe as observações.",
    invalid: "As observações têm caracteres inválidos.",
    too_long: "As observações devem ter no máximo 200 caracteres.",
};

pub const INVOICE_NUMBER: TextRules = TextRules {
    field: "invoice_number",
    missing: "Informe o número da nota.",
    invalid: "O número da nota tem caracteres inválidos.",
    too_long: "O número da nota deve ter no máximo 200 caracteres.",
};

pub const BANK_CODE: TextRules = TextRules {
    field: "bank.bank_code",
    missing: "Informe o código do banco.",
    invalid: "O código do banco tem caracteres inválidos.",
    too_long: "O código do banco deve ter no máximo 200 caracteres.",
};

pub const BRANCH: TextRules = TextRules {
    field: "bank.branch",
    missing: "Informe a agência.",
    invalid: "A agência tem caracteres inválidos.",
    too_long: "A agência deve ter no máximo 200 caracteres.",
};

pub const ACCOUNT_NUMBER: TextRules = TextRules {
    field: "bank.number",
    missing: "Informe o número da conta.",
    invalid: "O número da conta tem caracteres inválidos.",
    too_long: "O número da conta deve ter no máximo 200 caracteres.",
};

pub const RECOMPUTE_NOTE: TextRules = TextRules {
    field: "note",
    missing: "Informe o motivo para mover meses já pagos.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 200 caracteres.",
};

pub const UNMARK_REASON: TextRules = TextRules {
    field: "reason",
    missing: "Informe o motivo para desmarcar.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 200 caracteres.",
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
        assert_eq!(NAME.required("  Caixa \t").unwrap(), "Caixa");
    }

    #[test]
    fn rejects_a_blank_required_text() {
        assert_eq!(message_of(NAME.required("   ")), "Informe o nome.");
    }

    #[test]
    fn rejects_control_characters() {
        assert_eq!(
            message_of(NAME.required("Caixa\nloja")),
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
        assert_eq!(NOTES.optional(Some("  ")).unwrap(), None);
        assert_eq!(NOTES.optional(None).unwrap(), None);
    }
}
