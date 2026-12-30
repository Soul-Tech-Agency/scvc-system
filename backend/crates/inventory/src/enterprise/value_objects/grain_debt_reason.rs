use shared_kernel::DomainError;

const MIN_CHARS: usize = 10;
const MAX_CHARS: usize = 200;

/// What is missing when the reason is shorter than 10 characters.
pub const WAIVE: &str = "Escreva o motivo para não cobrar (pelo menos 10 caracteres).";
pub const WAIVE_REVERSAL: &str = "Escreva o motivo do estorno (pelo menos 10 caracteres).";

/// What stays in place of the typed reasons of a partner purged at his request (ADR 0046 R11.4).
pub const FORGOTTEN_REASON: &str = "Removido a pedido do titular";

/// The characters `grain_debt_actions_reason_check` trims.
fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{85}' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

/// The characters `grain_debt_actions_reason_check` refuses.
fn is_forbidden(c: char) -> bool {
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

/// The reason of a "Não cobrar" or of its reversal, trimmed: the same rule as the table's checks.
pub fn grain_debt_reason(input: &str, short: &str) -> Result<String, DomainError> {
    let refused = |message: &str| DomainError::Invalid {
        field: "reason",
        message: message.to_string(),
    };
    if input.chars().any(is_forbidden) {
        return Err(refused("O motivo tem caracteres inválidos."));
    }
    let text = input.trim_matches(is_space);
    let count = text.chars().count();
    if count < MIN_CHARS {
        return Err(refused(short));
    }
    if count > MAX_CHARS {
        return Err(refused("O motivo deve ter no máximo 200 caracteres."));
    }
    Ok(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_has_ten_to_two_hundred_visible_characters() {
        assert_eq!(
            grain_debt_reason("  Dez caract\u{a0}", WAIVE).unwrap(),
            "Dez caract"
        );
        assert!(grain_debt_reason(&"ã".repeat(200), WAIVE).is_ok());

        for refused in [
            "",
            "Nove car.",
            "\u{a0}\u{2003}Nove car.\u{3000}",
            "Dez\u{200c}caract",
            "Uma linha\nduas",
            &"a".repeat(201),
        ] {
            assert!(
                matches!(
                    grain_debt_reason(refused, WAIVE),
                    Err(DomainError::Invalid {
                        field: "reason",
                        ..
                    })
                ),
                "{refused:?}"
            );
        }
    }
}
