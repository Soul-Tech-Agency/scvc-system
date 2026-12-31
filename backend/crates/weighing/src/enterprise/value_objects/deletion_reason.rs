use shared_kernel::DomainError;

use crate::enterprise::value_objects::reason::REASON_MAX_CHARS;

const NOTE_MIN_LENGTH: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeletionReasonCode {
    Duplicate,
    WrongProducer,
    WrongProduct,
    WrongWeightRedone,
    TruckCancelled,
    Test,
    Redone,
    Other,
}

text_enum!(DeletionReasonCode, "reason", "Escolha um motivo da exclusão da lista.", {
    Duplicate => "duplicate",
    WrongProducer => "wrong_producer",
    WrongProduct => "wrong_product",
    WrongWeightRedone => "wrong_weight_redone",
    TruckCancelled => "truck_cancelled",
    Test => "test",
    Redone => "redone",
    Other => "other",
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletionReason {
    code: DeletionReasonCode,
    note: Option<String>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn allowed(character: char) -> bool {
    !character.is_control() || matches!(character, '\n' | '\r' | '\t')
}

impl DeletionReason {
    pub fn chosen(code: &str, note: Option<&str>) -> Result<Self, DomainError> {
        let code: DeletionReasonCode = code.trim().parse()?;
        if code == DeletionReasonCode::Redone {
            return Err(invalid("reason", "Escolha um motivo da exclusão da lista."));
        }
        Self::build(code, note)
    }

    pub fn restore(code: &str, note: Option<&str>) -> Result<Self, DomainError> {
        let code: DeletionReasonCode = code.parse()?;
        match (code, note) {
            (DeletionReasonCode::Other, Some(note)) if !note.trim().is_empty() => Ok(Self {
                code,
                note: Some(note.to_string()),
            }),
            (DeletionReasonCode::Other, _) | (_, Some(_)) => {
                Err(invalid("reason_note", "Texto do motivo inválido."))
            }
            (code, None) => Ok(Self { code, note: None }),
        }
    }

    fn build(code: DeletionReasonCode, note: Option<&str>) -> Result<Self, DomainError> {
        let note = note.map(str::trim).filter(|note| !note.is_empty());
        match (code, note) {
            (DeletionReasonCode::Other, None) => Err(invalid(
                "note",
                "Descreva o motivo da exclusão com pelo menos 10 caracteres.",
            )),
            (DeletionReasonCode::Other, Some(note)) => {
                if !note.chars().all(allowed) {
                    return Err(invalid(
                        "note",
                        "O motivo da exclusão tem caracteres inválidos.",
                    ));
                }
                let length = note.chars().count();
                if length < NOTE_MIN_LENGTH {
                    return Err(invalid(
                        "note",
                        "Descreva o motivo da exclusão com pelo menos 10 caracteres.",
                    ));
                }
                if length > REASON_MAX_CHARS {
                    return Err(invalid(
                        "note",
                        "O motivo da exclusão deve ter no máximo 10.000 caracteres.",
                    ));
                }
                Ok(Self {
                    code,
                    note: Some(note.to_string()),
                })
            }
            (_, Some(_)) => Err(invalid(
                "note",
                "O texto do motivo só vale com o motivo \"Outro\".",
            )),
            (code, None) => Ok(Self { code, note: None }),
        }
    }

    pub fn code(&self) -> DeletionReasonCode {
        self.code
    }

    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(result: Result<DeletionReason, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected an invalid reason, got {other:?}"),
        }
    }

    #[test]
    fn every_code_reads_back_as_itself() {
        for code in DeletionReasonCode::ALL {
            assert_eq!(code.as_str().parse::<DeletionReasonCode>().unwrap(), *code);
        }
    }

    #[test]
    fn a_person_picks_one_of_the_fixed_codes_without_a_text() {
        for code in [
            "duplicate",
            "wrong_producer",
            "wrong_product",
            "wrong_weight_redone",
            "truck_cancelled",
            "test",
        ] {
            let reason = DeletionReason::chosen(code, None).unwrap();
            assert_eq!(reason.code().as_str(), code);
            assert_eq!(reason.note(), None);
        }
        assert!(DeletionReason::chosen("duplicate", Some("   ")).is_ok());
    }

    #[test]
    fn an_unknown_code_or_the_pairings_redone_is_refused_to_a_person() {
        assert_eq!(field(DeletionReason::chosen("lost", None)), "reason");
        assert_eq!(field(DeletionReason::chosen("redone", None)), "reason");
        assert!(DeletionReason::restore("redone", None).is_ok());
    }

    #[test]
    fn other_needs_a_trimmed_text_of_ten_to_ten_thousand_characters() {
        assert_eq!(field(DeletionReason::chosen("other", None)), "note");
        assert_eq!(
            field(DeletionReason::chosen("other", Some(" 123456789 "))),
            "note"
        );
        assert_eq!(
            DeletionReason::chosen("other", Some("  Pesagem de calibração  "))
                .unwrap()
                .note(),
            Some("Pesagem de calibração")
        );
        assert!(DeletionReason::chosen("other", Some(&"é".repeat(REASON_MAX_CHARS))).is_ok());
        assert_eq!(
            field(DeletionReason::chosen(
                "other",
                Some(&"a".repeat(REASON_MAX_CHARS + 1))
            )),
            "note"
        );
        assert!(DeletionReason::chosen("other", Some("Linha um.\nLinha dois.")).is_ok());
        assert_eq!(
            field(DeletionReason::chosen(
                "other",
                Some("Pesagem\u{0}de teste")
            )),
            "note"
        );
    }

    #[test]
    fn a_text_is_refused_with_any_code_but_other() {
        assert_eq!(
            field(DeletionReason::chosen(
                "duplicate",
                Some("Pesagem repetida")
            )),
            "note"
        );
    }

    #[test]
    fn a_stored_reason_is_restored_or_refused_when_its_text_breaks_the_rule() {
        assert!(DeletionReason::restore("other", Some("Pesagem de calibração")).is_ok());
        assert!(DeletionReason::restore("other", None).is_err());
        assert!(DeletionReason::restore("test", Some("x")).is_err());
    }
}
