use shared_kernel::DomainError;

/// The longest name, code or number.
pub const MAX_LENGTH: usize = 200;
/// The longest note or description, and the longest text read back.
pub const LONG_LENGTH: usize = 10_000;

pub use shared_kernel::text::is_hidden;

pub struct TextRules {
    pub field: &'static str,
    pub missing: &'static str,
    pub invalid: &'static str,
    pub too_long: &'static str,
    pub max: usize,
}

pub const NAME: TextRules = TextRules {
    field: "name",
    missing: "Informe o nome.",
    invalid: "O nome tem caracteres inválidos.",
    too_long: "O nome deve ter no máximo 200 caracteres.",
    max: MAX_LENGTH,
};

pub const CARD_BRAND: TextRules = TextRules {
    field: "brand",
    missing: "Informe a bandeira do cartão.",
    invalid: "A bandeira tem caracteres inválidos.",
    too_long: "A bandeira deve ter no máximo 200 caracteres.",
    max: MAX_LENGTH,
};

pub const DESCRIPTION: TextRules = TextRules {
    field: "description",
    missing: "Informe a descrição.",
    invalid: "A descrição tem caracteres inválidos.",
    too_long: "A descrição deve ter no máximo 10.000 caracteres.",
    max: LONG_LENGTH,
};

pub const NOTES: TextRules = TextRules {
    field: "notes",
    missing: "Informe as observações.",
    invalid: "As observações têm caracteres inválidos.",
    too_long: "As observações devem ter no máximo 10.000 caracteres.",
    max: LONG_LENGTH,
};

pub const INVOICE_NUMBER: TextRules = TextRules {
    field: "invoice_number",
    missing: "Informe o número da nota.",
    invalid: "O número da nota tem caracteres inválidos.",
    too_long: "O número da nota deve ter no máximo 200 caracteres.",
    max: MAX_LENGTH,
};

pub const BANK_CODE: TextRules = TextRules {
    field: "bank.bank_code",
    missing: "Informe o código do banco.",
    invalid: "O código do banco tem caracteres inválidos.",
    too_long: "O código do banco deve ter no máximo 200 caracteres.",
    max: MAX_LENGTH,
};

pub const BRANCH: TextRules = TextRules {
    field: "bank.branch",
    missing: "Informe a agência.",
    invalid: "A agência tem caracteres inválidos.",
    too_long: "A agência deve ter no máximo 200 caracteres.",
    max: MAX_LENGTH,
};

pub const ACCOUNT_NUMBER: TextRules = TextRules {
    field: "bank.number",
    missing: "Informe o número da conta.",
    invalid: "O número da conta tem caracteres inválidos.",
    too_long: "O número da conta deve ter no máximo 200 caracteres.",
    max: MAX_LENGTH,
};

pub const RECOMPUTE_NOTE: TextRules = TextRules {
    field: "note",
    missing: "Informe o motivo para mover meses já pagos.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 10.000 caracteres.",
    max: LONG_LENGTH,
};

pub const UNMARK_REASON: TextRules = TextRules {
    field: "reason",
    missing: "Informe o motivo para desmarcar.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 200 caracteres.",
    max: MAX_LENGTH,
};

pub const WITHDRAWAL_REASON: TextRules = TextRules {
    field: "reason",
    missing: "Informe o motivo.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 200 caracteres.",
    max: MAX_LENGTH,
};

impl TextRules {
    fn invalid(&self, message: &str) -> DomainError {
        DomainError::Invalid {
            field: self.field,
            message: message.to_string(),
        }
    }

    pub fn optional(&self, input: Option<&str>) -> Result<Option<String>, DomainError> {
        self.bounded(input, self.max)
    }

    /// Reads a saved text, also one longer than what can be written.
    pub fn stored(&self, input: Option<&str>) -> Result<Option<String>, DomainError> {
        self.bounded(input, LONG_LENGTH)
    }

    fn bounded(&self, input: Option<&str>, max: usize) -> Result<Option<String>, DomainError> {
        let Some(text) = input.map(str::trim).filter(|text| !text.is_empty()) else {
            return Ok(None);
        };
        if text.chars().any(char::is_control) {
            return Err(self.invalid(self.invalid));
        }
        if text.chars().count() > max {
            return Err(self.invalid(self.too_long));
        }
        Ok(Some(text.to_string()))
    }

    pub fn required(&self, input: &str) -> Result<String, DomainError> {
        self.optional(Some(input))?
            .ok_or_else(|| self.invalid(self.missing))
    }

    pub fn stored_required(&self, input: &str) -> Result<String, DomainError> {
        self.stored(Some(input))?
            .ok_or_else(|| self.invalid(self.missing))
    }
}

/// A copy of `text` of at most `max` characters, ending in "…" when it is cut.
pub fn shortened(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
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

    #[test]
    fn a_note_and_a_description_take_ten_thousand_characters_and_no_more() {
        let text = "ã".repeat(10_000);
        for (rules, field, too_long) in [
            (
                DESCRIPTION,
                "description",
                "A descrição deve ter no máximo 10.000 caracteres.",
            ),
            (
                NOTES,
                "notes",
                "As observações devem ter no máximo 10.000 caracteres.",
            ),
            (
                RECOMPUTE_NOTE,
                "note",
                "O motivo deve ter no máximo 10.000 caracteres.",
            ),
        ] {
            assert_eq!(rules.required(&text).unwrap(), text);
            assert!(matches!(
                rules.required(&"a".repeat(10_001)),
                Err(DomainError::Invalid { field: refused, message })
                    if refused == field && message == too_long
            ));
        }
    }

    #[test]
    fn a_copy_is_cut_with_an_ellipsis_only_above_its_size() {
        assert_eq!(shortened(&"ã".repeat(200), 200), "ã".repeat(200));
        assert_eq!(
            shortened(&"ã".repeat(201), 200),
            format!("{}…", "ã".repeat(199))
        );
    }
}
