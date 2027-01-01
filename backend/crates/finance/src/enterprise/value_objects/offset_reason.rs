use shared_kernel::DomainError;

pub const REASON_MIN_CHARS: usize = 10;
pub const REASON_MAX_CHARS: usize = 200;

pub fn is_reason_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{85}' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

pub fn is_reason_forbidden(c: char) -> bool {
    matches!(
        c,
        '\u{0}'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{3164}'
            | '\u{feff}'
            | '\u{ffa0}'
    )
}

pub struct OffsetReasonRules {
    pub field: &'static str,
    pub short: &'static str,
    pub invalid: &'static str,
    pub too_long: &'static str,
}

pub const NOT_CHARGED_REASON: OffsetReasonRules = OffsetReasonRules {
    field: "reason",
    short: "Escreva o motivo para Não cobrar (pelo menos 10 caracteres).",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 200 caracteres.",
};

pub const REVERSAL_REASON: OffsetReasonRules = OffsetReasonRules {
    field: "reason",
    short: "Escreva o motivo do estorno (pelo menos 10 caracteres).",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 200 caracteres.",
};

pub const BROKER_DEBIT_REASON: OffsetReasonRules = OffsetReasonRules {
    field: "reason",
    short: "Escreva o motivo, com pelo menos 10 caracteres.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 200 caracteres.",
};

const ENCONTRO_REASON: OffsetReasonRules = OffsetReasonRules {
    field: "reason",
    short: "Informe o motivo do encontro de contas.",
    invalid: "O motivo tem caracteres inválidos.",
    too_long: "O motivo deve ter no máximo 200 caracteres.",
};

/// ADR 0048 D2.2: an encontro asks for a reason, of any length up to the maximum.
pub fn check_encontro_reason(input: &str) -> Result<String, DomainError> {
    ENCONTRO_REASON.check_from(1, input)
}

impl OffsetReasonRules {
    fn invalid(&self, message: &str) -> DomainError {
        DomainError::Invalid {
            field: self.field,
            message: message.to_string(),
        }
    }

    pub fn check(&self, input: &str) -> Result<String, DomainError> {
        self.check_from(REASON_MIN_CHARS, input)
    }

    fn check_from(&self, min: usize, input: &str) -> Result<String, DomainError> {
        if input.chars().any(is_reason_forbidden) {
            return Err(self.invalid(self.invalid));
        }
        let text = input.trim_matches(is_reason_space);
        let count = text.chars().count();
        if count < min {
            return Err(self.invalid(self.short));
        }
        if count > REASON_MAX_CHARS {
            return Err(self.invalid(self.too_long));
        }
        Ok(text.to_string())
    }
}

#[cfg(test)]
pub(crate) const SAMPLES: &[(&str, bool)] = &[
    ("Dez caract", true),
    ("Nove car.", false),
    ("\u{a0}\u{2003}Nove car.\u{3000}", false),
    ("\u{202f}\u{202f}Nove car.\u{202f}", false),
    ("\u{feff}Nove car.\u{feff}\u{feff}", false),
    ("\u{2060}Nove car.\u{2060}", false),
    ("\u{200c}Nove car.\u{200d}", false),
    ("\u{1680}\u{180e}Nove car.\u{205f}", false),
    ("\u{feff} Dez caract \u{2060}", false),
    ("Dez\u{200c}caract", false),
    ("\u{202f}\u{2003} Dez caract \u{3000}\u{a0}", true),
    (
        "\u{3164}\u{3164}\u{3164}\u{3164}\u{3164}\u{3164}\u{3164}\u{3164}\u{3164}\u{3164}",
        false,
    ),
    (
        "a\u{200b}\u{200b}\u{200b}\u{200b}\u{200b}\u{200b}\u{200b}\u{200b}b",
        false,
    ),
    ("Motivo com\u{ffa0}filler", false),
    ("Motivo com\u{115f}\u{1160}fillers", false),
    ("Motivo com\u{34f}\u{61c}marcas", false),
    ("Motivo com\u{2064}invisível", false),
    ("Motivo com\u{202e}bidi", false),
    ("Motivo com\u{2066}isolado\u{2069}", false),
    ("Motivo com\u{2028}linha", false),
    ("Motivo com\u{85}C1 no meio", false),
    ("Motivo com\u{9f}C1 no meio", false),
    ("Motivo com\u{1b}escape", false),
    ("\tMotivo com tabulação", false),
    ("Motivo com\u{7f}DEL", false),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn message_of(result: Result<String, DomainError>) -> String {
        match result {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "reason");
                message
            }
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn every_sample_is_accepted_or_refused_as_listed() {
        for (input, expected) in SAMPLES {
            assert_eq!(
                NOT_CHARGED_REASON.check(input).is_ok(),
                *expected,
                "{input:?}"
            );
        }
    }

    #[test]
    fn stores_the_reason_trimmed_of_unicode_spaces() {
        assert_eq!(
            NOT_CHARGED_REASON
                .check("\u{2003}\u{a0} Cliente quitou por fora \u{3000}")
                .unwrap(),
            "Cliente quitou por fora"
        );
    }

    #[test]
    fn rejects_a_reason_under_10_characters_after_trimming() {
        assert_eq!(
            message_of(NOT_CHARGED_REASON.check("\u{202f} Nove car. \u{205f}")),
            NOT_CHARGED_REASON.short
        );
        assert_eq!(
            message_of(REVERSAL_REASON.check("curto")),
            REVERSAL_REASON.short
        );
    }

    #[test]
    fn rejects_a_reason_over_200_characters() {
        assert!(NOT_CHARGED_REASON.check(&"ç".repeat(200)).is_ok());
        assert_eq!(
            message_of(NOT_CHARGED_REASON.check(&"ç".repeat(201))),
            NOT_CHARGED_REASON.too_long
        );
    }

    #[test]
    fn rejects_control_bidi_line_separator_and_invisible_characters_anywhere() {
        for c in [
            '\u{0}', '\u{1f}', '\u{7f}', '\u{85}', '\u{9f}', '\u{202a}', '\u{202e}', '\u{2066}',
            '\u{2069}', '\u{2028}', '\u{2029}', '\u{34f}', '\u{61c}', '\u{115f}', '\u{1160}',
            '\u{180e}', '\u{200b}', '\u{200f}', '\u{2060}', '\u{2064}', '\u{3164}', '\u{feff}',
            '\u{ffa0}',
        ] {
            assert_eq!(
                message_of(NOT_CHARGED_REASON.check(&format!("Motivo válido{c}"))),
                NOT_CHARGED_REASON.invalid,
                "U+{:04X}",
                c as u32
            );
        }
    }
}
