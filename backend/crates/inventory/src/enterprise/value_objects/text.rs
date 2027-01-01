use shared_kernel::DomainError;

const MAX_LENGTH: usize = 200;
const LONG_LENGTH: usize = 10_000;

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

pub const REASON: TextRules = TextRules {
    field: "reason",
    missing: "Informe o motivo.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 10.000 caracteres.",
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
        let max = if self.field == "reason" {
            LONG_LENGTH
        } else {
            MAX_LENGTH
        };
        if text.chars().count() > max {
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
        assert_eq!(NAME.required("  Soja \t").unwrap(), "Soja");
    }

    #[test]
    fn rejects_a_blank_required_text() {
        assert_eq!(message_of(NAME.required("   ")), "Informe o nome.");
    }

    #[test]
    fn rejects_control_characters() {
        assert_eq!(
            message_of(NAME.required("Soja\nverde")),
            "O nome tem caracteres inválidos."
        );
        assert_eq!(
            message_of(NAME.required("Soja\u{0}")),
            "O nome tem caracteres inválidos."
        );
    }

    #[test]
    fn accepts_two_hundred_characters_counted_as_characters() {
        let text = "ã".repeat(200);

        assert_eq!(NAME.required(&text).unwrap(), text);
    }

    #[test]
    fn rejects_more_than_two_hundred_characters() {
        assert_eq!(
            message_of(NAME.required(&"a".repeat(201))),
            "O nome deve ter no máximo 200 caracteres."
        );
    }

    #[test]
    fn a_reason_takes_ten_thousand_characters_and_no_more() {
        let text = "ã".repeat(10_000);

        assert_eq!(REASON.optional(Some(&text)).unwrap(), Some(text));
        assert!(matches!(
            REASON.optional(Some(&"a".repeat(10_001))),
            Err(DomainError::Invalid { field: "reason", message })
                if message == "O motivo deve ter no máximo 10.000 caracteres."
        ));
    }

    #[test]
    fn a_blank_optional_text_is_none() {
        assert_eq!(REASON.optional(Some("  ")).unwrap(), None);
        assert_eq!(REASON.optional(None).unwrap(), None);
    }
}
