use shared_kernel::DomainError;

const SHORT_LIMIT: usize = 200;
const FREE_LIMIT: usize = 10_000;
const COMMENT_LIMIT: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKind {
    Short,
    Free,
    /// Free text the database still holds to 2,000 characters.
    Comment,
}

pub struct TextRules {
    pub field: &'static str,
    pub kind: TextKind,
    pub missing: &'static str,
    pub invalid: &'static str,
    pub too_long: &'static str,
}

pub const AREA_NAME: TextRules = TextRules {
    field: "name",
    kind: TextKind::Short,
    missing: "Informe o nome da área.",
    invalid: "O nome da área tem caracteres inválidos.",
    too_long: "O nome da área deve ter no máximo 200 caracteres.",
};

pub const SECTOR_NAME: TextRules = TextRules {
    field: "name",
    kind: TextKind::Short,
    missing: "Informe o nome do setor.",
    invalid: "O nome do setor tem caracteres inválidos.",
    too_long: "O nome do setor deve ter no máximo 200 caracteres.",
};

pub const WHAT_TO_LOOK_AT: TextRules = TextRules {
    field: "what_to_look_at",
    kind: TextKind::Free,
    missing: "Informe o que olhar.",
    invalid: "O que olhar tem caracteres inválidos.",
    too_long: "O que olhar deve ter no máximo 10.000 caracteres.",
};

pub const TASK_TITLE: TextRules = TextRules {
    field: "title",
    kind: TextKind::Short,
    missing: "Informe a tarefa.",
    invalid: "A tarefa tem caracteres inválidos.",
    too_long: "A tarefa deve ter no máximo 200 caracteres.",
};

pub const DESCRIPTION: TextRules = TextRules {
    field: "description",
    kind: TextKind::Free,
    missing: "Informe a descrição.",
    invalid: "A descrição tem caracteres inválidos.",
    too_long: "A descrição deve ter no máximo 10.000 caracteres.",
};

pub const NOTES: TextRules = TextRules {
    field: "notes",
    kind: TextKind::Free,
    missing: "Informe as observações.",
    invalid: "As observações têm caracteres inválidos.",
    too_long: "As observações devem ter no máximo 10.000 caracteres.",
};

pub const CANCEL_REASON: TextRules = TextRules {
    field: "reason",
    kind: TextKind::Free,
    missing: "Informe o motivo do cancelamento.",
    invalid: "O motivo do cancelamento tem caracteres inválidos.",
    too_long: "O motivo do cancelamento deve ter no máximo 10.000 caracteres.",
};

pub const POINT: TextRules = TextRules {
    field: "point",
    kind: TextKind::Short,
    missing: "Informe o ponto.",
    invalid: "O ponto tem caracteres inválidos.",
    too_long: "O ponto deve ter no máximo 200 caracteres.",
};

pub const OBSERVATION_TEXT: TextRules = TextRules {
    field: "text",
    kind: TextKind::Free,
    missing: "Descreva o que foi visto.",
    invalid: "O que foi visto tem caracteres inválidos.",
    too_long: "O que foi visto deve ter no máximo 10.000 caracteres.",
};

pub const ACTION_TITLE: TextRules = TextRules {
    field: "action.title",
    kind: TextKind::Short,
    missing: "Informe a ação.",
    invalid: "A ação tem caracteres inválidos.",
    too_long: "A ação deve ter no máximo 200 caracteres.",
};

pub const STEP_TEXT: TextRules = TextRules {
    field: "text",
    kind: TextKind::Short,
    missing: "Informe o passo.",
    invalid: "O passo tem caracteres inválidos.",
    too_long: "O passo deve ter no máximo 200 caracteres.",
};

pub const COMMENT_TEXT: TextRules = TextRules {
    field: "text",
    kind: TextKind::Comment,
    missing: "Escreva o comentário.",
    invalid: "O comentário tem caracteres inválidos.",
    too_long: "O comentário deve ter no máximo 2.000 caracteres.",
};

pub const ROUTINE_TITLE: TextRules = TextRules {
    field: "title",
    kind: TextKind::Short,
    missing: "Informe a rotina.",
    invalid: "A rotina tem caracteres inválidos.",
    too_long: "A rotina deve ter no máximo 200 caracteres.",
};

pub const CHECKLIST_ITEM: TextRules = TextRules {
    field: "items",
    kind: TextKind::Short,
    missing: "Informe o item.",
    invalid: "O item tem caracteres inválidos.",
    too_long: "O item deve ter no máximo 200 caracteres.",
};

pub const SEARCH: TextRules = TextRules {
    field: "search",
    kind: TextKind::Short,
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

    fn allowed(&self, character: char) -> bool {
        match self.kind {
            TextKind::Short => !character.is_control(),
            TextKind::Free | TextKind::Comment => {
                !character.is_control() || matches!(character, '\n' | '\r')
            }
        }
    }

    fn limit(&self) -> usize {
        match self.kind {
            TextKind::Short => SHORT_LIMIT,
            TextKind::Free => FREE_LIMIT,
            TextKind::Comment => COMMENT_LIMIT,
        }
    }

    pub fn optional(&self, input: Option<&str>) -> Result<Option<String>, DomainError> {
        let Some(text) = input.map(str::trim).filter(|text| !text.is_empty()) else {
            return Ok(None);
        };
        if !text.chars().all(|character| self.allowed(character)) {
            return Err(self.error(self.invalid));
        }
        if text.chars().count() > self.limit() {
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

    fn message_of<T: std::fmt::Debug>(result: Result<T, DomainError>, field: &str) -> String {
        match result {
            Err(DomainError::Invalid {
                field: found,
                message,
            }) => {
                assert_eq!(found, field);
                message
            }
            other => panic!("expected an invalid {field}, got {other:?}"),
        }
    }

    #[test]
    fn trims_the_text() {
        assert_eq!(
            TASK_TITLE.required("  Trocar lâmpada da moega \t").unwrap(),
            "Trocar lâmpada da moega"
        );
    }

    #[test]
    fn rejects_a_blank_required_text_with_its_message() {
        assert_eq!(
            message_of(TASK_TITLE.required("   "), "title"),
            "Informe a tarefa."
        );
        assert_eq!(
            message_of(OBSERVATION_TEXT.required(""), "text"),
            "Descreva o que foi visto."
        );
    }

    #[test]
    fn a_blank_optional_text_is_absent() {
        assert_eq!(DESCRIPTION.optional(Some("  \n ")).unwrap(), None);
        assert_eq!(DESCRIPTION.optional(None).unwrap(), None);
    }

    #[test]
    fn a_short_text_refuses_line_breaks_and_control_characters() {
        assert_eq!(
            message_of(TASK_TITLE.required("Trocar\nlâmpada"), "title"),
            "A tarefa tem caracteres inválidos."
        );
    }

    #[test]
    fn a_free_text_keeps_its_line_breaks_but_refuses_other_control_characters() {
        assert_eq!(
            NOTES.required("Primeira linha\r\nSegunda").unwrap(),
            "Primeira linha\r\nSegunda"
        );
        assert_eq!(
            message_of(NOTES.required("Sino\u{7}"), "notes"),
            "As observações têm caracteres inválidos."
        );
    }

    #[test]
    fn a_short_text_holds_200_characters_and_a_free_one_2000() {
        assert!(TASK_TITLE.required(&"á".repeat(200)).is_ok());
        assert_eq!(
            message_of(TASK_TITLE.required(&"á".repeat(201)), "title"),
            "A tarefa deve ter no máximo 200 caracteres."
        );
        assert!(DESCRIPTION.required(&"a".repeat(10_000)).is_ok());
        assert_eq!(
            message_of(DESCRIPTION.required(&"a".repeat(10_001)), "description"),
            "A descrição deve ter no máximo 10.000 caracteres."
        );
    }
}
