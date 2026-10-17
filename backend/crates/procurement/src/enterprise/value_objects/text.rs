use shared_kernel::DomainError;

const MAX_LENGTH: usize = 200;

pub struct TextRules {
    pub field: &'static str,
    pub missing: &'static str,
    pub invalid: &'static str,
    pub too_long: &'static str,
}

pub const ITEM: TextRules = TextRules {
    field: "item",
    missing: "Informe o item ou o serviço.",
    invalid: "O item tem caracteres inválidos.",
    too_long: "O item deve ter no máximo 200 caracteres.",
};

pub const REQUESTED_BY: TextRules = TextRules {
    field: "requested_by",
    missing: "Informe quem pediu.",
    invalid: "O nome de quem pediu tem caracteres inválidos.",
    too_long: "O nome de quem pediu deve ter no máximo 200 caracteres.",
};

pub const NOTES: TextRules = TextRules {
    field: "notes",
    missing: "Informe as observações.",
    invalid: "As observações têm caracteres inválidos.",
    too_long: "As observações devem ter no máximo 200 caracteres.",
};

pub const STORE_NAME: TextRules = TextRules {
    field: "store_name",
    missing: "Informe a loja.",
    invalid: "O nome da loja tem caracteres inválidos.",
    too_long: "O nome da loja deve ter no máximo 200 caracteres.",
};

pub const CHOICE_REASON: TextRules = TextRules {
    field: "reason",
    missing: "Informe por que não escolheu o menor preço.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 200 caracteres.",
};

pub const BOUGHT_BY: TextRules = TextRules {
    field: "bought_by",
    missing: "Informe quem comprou.",
    invalid: "O nome de quem comprou tem caracteres inválidos.",
    too_long: "O nome de quem comprou deve ter no máximo 200 caracteres.",
};

pub const APPROVAL_NOTE: TextRules = TextRules {
    field: "note",
    missing: "Informe a observação.",
    invalid: "A observação tem caracteres inválidos.",
    too_long: "A observação deve ter no máximo 200 caracteres.",
};

pub const CANCEL_REASON: TextRules = TextRules {
    field: "reason",
    missing: "Informe o motivo do cancelamento.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 200 caracteres.",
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
        if text.chars().count() > MAX_LENGTH {
            return Err(self.error(self.too_long));
        }
        Ok(Some(text.to_string()))
    }

    pub fn required(&self, input: Option<&str>) -> Result<String, DomainError> {
        self.optional(input)?
            .ok_or_else(|| self.error(self.missing))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(error: DomainError) -> (&'static str, String) {
        match error {
            DomainError::Invalid { field, message } => (field, message),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn trims_the_text() {
        assert_eq!(
            ITEM.required(Some("  Cimento CP-II 50 kg ")).unwrap(),
            "Cimento CP-II 50 kg"
        );
    }

    #[test]
    fn a_required_text_that_is_blank_is_missing() {
        assert_eq!(
            message(ITEM.required(Some("   ")).unwrap_err()),
            ("item", "Informe o item ou o serviço.".to_string())
        );
        assert!(ITEM.required(None).is_err());
    }

    #[test]
    fn an_optional_blank_text_is_none() {
        assert_eq!(NOTES.optional(Some("  ")).unwrap(), None);
    }

    #[test]
    fn rejects_control_characters() {
        assert_eq!(
            message(NOTES.optional(Some("linha\nquebrada")).unwrap_err()),
            (
                "notes",
                "As observações têm caracteres inválidos.".to_string()
            )
        );
    }

    #[test]
    fn rejects_more_than_200_characters() {
        assert!(STORE_NAME.required(Some(&"a".repeat(200))).is_ok());
        assert_eq!(
            message(STORE_NAME.required(Some(&"a".repeat(201))).unwrap_err()),
            (
                "store_name",
                "O nome da loja deve ter no máximo 200 caracteres.".to_string()
            )
        );
    }

    #[test]
    fn every_typed_text_is_trimmed_and_limited_on_its_own_field() {
        let rules = [
            (&ITEM, "item"),
            (&REQUESTED_BY, "requested_by"),
            (&NOTES, "notes"),
            (&STORE_NAME, "store_name"),
            (&CHOICE_REASON, "reason"),
            (&BOUGHT_BY, "bought_by"),
            (&APPROVAL_NOTE, "note"),
            (&CANCEL_REASON, "reason"),
        ];

        for (rule, field) in rules {
            assert_eq!(rule.required(Some("  valor  ")).unwrap(), "valor");
            assert_eq!(rule.required(Some(&"a".repeat(200))).unwrap().len(), 200);
            for invalid in [Some("   "), None, Some("linha\nquebrada"), Some("com\ttab")] {
                assert_eq!(message(rule.required(invalid).unwrap_err()).0, field);
            }
            assert_eq!(
                message(rule.required(Some(&"a".repeat(201))).unwrap_err()).0,
                field
            );
            assert_eq!(rule.optional(Some("  ")).unwrap(), None);
            assert_eq!(rule.optional(None).unwrap(), None);
            assert_eq!(
                message(rule.optional(Some(&"a".repeat(201))).unwrap_err()).0,
                field
            );
        }
    }

    #[test]
    fn the_limit_counts_characters_not_bytes() {
        assert!(ITEM.required(Some(&"é".repeat(200))).is_ok());
        assert!(ITEM.required(Some(&"é".repeat(201))).is_err());
    }
}
