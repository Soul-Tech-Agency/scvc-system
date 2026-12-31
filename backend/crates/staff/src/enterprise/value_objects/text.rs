use shared_kernel::DomainError;

const MAX_LENGTH: usize = 200;
const LONG_LENGTH: usize = 10_000;

pub struct TextRules {
    pub field: &'static str,
    pub missing: &'static str,
    pub invalid: &'static str,
    pub too_long: &'static str,
    pub min_length: usize,
}

pub const JOB_TITLE: TextRules = TextRules {
    field: "job_title",
    missing: "Informe a função.",
    invalid: "A função tem caracteres inválidos.",
    too_long: "A função deve ter no máximo 200 caracteres.",
    min_length: 1,
};

pub const NOTES: TextRules = TextRules {
    field: "notes",
    missing: "Informe as observações.",
    invalid: "As observações têm caracteres inválidos.",
    too_long: "As observações devem ter no máximo 10.000 caracteres.",
    min_length: 1,
};

pub const ADJUSTMENT_REASON: TextRules = TextRules {
    field: "reason",
    missing: "Informe o motivo do ajuste.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 10.000 caracteres.",
    min_length: 3,
};

pub const SALARY_EDIT_REASON: TextRules = TextRules {
    field: "reason",
    missing: "Informe o motivo da alteração.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 10.000 caracteres.",
    min_length: 3,
};

pub const SALARY_STOP_REASON: TextRules = TextRules {
    field: "reason",
    missing: "Informe o motivo da parada.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 10.000 caracteres.",
    min_length: 3,
};

pub const REOPEN_REASON: TextRules = TextRules {
    field: "reason",
    missing: "Informe o motivo da reabertura.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 10.000 caracteres.",
    min_length: 1,
};

pub const LONG_NIGHT_REASON: TextRules = TextRules {
    field: "reason",
    missing: "Informe o motivo da jornada.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 10.000 caracteres.",
    min_length: 3,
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
        let length = text.chars().count();
        let max = match self.field {
            "notes" | "reason" => LONG_LENGTH,
            _ => MAX_LENGTH,
        };
        if length > max {
            return Err(self.invalid(self.too_long));
        }
        if length < self.min_length {
            return Err(self.invalid(self.missing));
        }
        Ok(Some(text.to_string()))
    }

    pub fn required(&self, input: Option<&str>) -> Result<String, DomainError> {
        self.optional(input)?
            .ok_or_else(|| self.invalid(self.missing))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message_of(rules: &TextRules, input: &str) -> String {
        match rules.required(Some(input)) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, rules.field);
                message
            }
            other => panic!("expected an invalid text, got {other:?}"),
        }
    }

    #[test]
    fn trims_the_text() {
        assert_eq!(
            JOB_TITLE
                .required(Some("  Operador de secador \t"))
                .unwrap(),
            "Operador de secador"
        );
    }

    #[test]
    fn a_missing_or_blank_required_text_is_invalid() {
        assert_eq!(message_of(&JOB_TITLE, "   "), "Informe a função.");
        assert!(matches!(
            JOB_TITLE.required(None),
            Err(DomainError::Invalid {
                field: "job_title",
                ..
            })
        ));
    }

    #[test]
    fn rejects_control_characters_line_breaks_included() {
        assert_eq!(
            message_of(&NOTES, "Turno\nnoite"),
            "As observações têm caracteres inválidos."
        );
    }

    #[test]
    fn accepts_two_hundred_characters_and_rejects_more() {
        assert!(JOB_TITLE.required(Some(&"ã".repeat(200))).is_ok());
        assert_eq!(
            message_of(&JOB_TITLE, &"a".repeat(201)),
            "A função deve ter no máximo 200 caracteres."
        );
    }

    #[test]
    fn an_adjustment_reason_needs_three_characters() {
        assert_eq!(
            message_of(&ADJUSTMENT_REASON, " ab "),
            "Informe o motivo do ajuste."
        );
        assert_eq!(
            message_of(&ADJUSTMENT_REASON, ""),
            "Informe o motivo do ajuste."
        );
        assert!(ADJUSTMENT_REASON.required(Some("abc")).is_ok());
    }

    #[test]
    fn a_blank_optional_text_is_none() {
        assert_eq!(NOTES.optional(Some("  ")).unwrap(), None);
        assert_eq!(NOTES.optional(None).unwrap(), None);
    }
}
