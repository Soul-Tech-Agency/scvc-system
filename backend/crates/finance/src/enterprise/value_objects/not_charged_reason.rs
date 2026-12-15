use std::ops::RangeInclusive;

use shared_kernel::DomainError;

pub const REASON_MIN: usize = 10;
pub const REASON_MAX: usize = 200;

pub const REASON_TOO_SHORT: &str = "Escreva o motivo para não cobrar (pelo menos 10 caracteres).";
pub const REVERSAL_REASON_TOO_SHORT: &str =
    "Escreva o motivo do estorno (pelo menos 10 caracteres).";
const REASON_TOO_LONG: &str = "Use no máximo 200 caracteres.";
const REASON_CONTROL: &str = "O motivo não pode ter quebras de linha nem caracteres de controle.";

const EXTRA_SPACES: [RangeInclusive<char>; 7] = [
    '\u{00a0}'..='\u{00a0}',
    '\u{180e}'..='\u{180e}',
    '\u{2000}'..='\u{200f}',
    '\u{202f}'..='\u{202f}',
    '\u{205f}'..='\u{2060}',
    '\u{3000}'..='\u{3000}',
    '\u{feff}'..='\u{feff}',
];

const REFUSED: [RangeInclusive<char>; 6] = [
    '\u{0000}'..='\u{001f}',
    '\u{007f}'..='\u{009f}',
    '\u{2028}'..='\u{2029}',
    '\u{202a}'..='\u{202e}',
    '\u{2066}'..='\u{2069}',
    '\u{0085}'..='\u{0085}',
];

fn is_trimmed(character: char) -> bool {
    character.is_whitespace() || EXTRA_SPACES.iter().any(|range| range.contains(&character))
}

fn is_refused(character: char) -> bool {
    character.is_control() || REFUSED.iter().any(|range| range.contains(&character))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotChargedReason(String);

impl NotChargedReason {
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        Self::checked(text, REASON_TOO_SHORT)
    }

    pub fn parse_reversal(text: &str) -> Result<Self, DomainError> {
        Self::checked(text, REVERSAL_REASON_TOO_SHORT)
    }

    fn checked(text: &str, too_short: &str) -> Result<Self, DomainError> {
        let invalid = |message: &str| DomainError::Invalid {
            field: "reason",
            message: message.to_string(),
        };
        if text.chars().any(is_refused) {
            return Err(invalid(REASON_CONTROL));
        }
        let trimmed = text.trim_matches(is_trimmed);
        let length = trimmed.chars().count();
        if length < REASON_MIN {
            return Err(invalid(too_short));
        }
        if length > REASON_MAX {
            return Err(invalid(REASON_TOO_LONG));
        }
        Ok(Self(trimmed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(result: Result<NotChargedReason, DomainError>) -> String {
        match result {
            Err(DomainError::Invalid {
                field: "reason",
                message,
            }) => message,
            other => panic!("expected invalid reason, got {other:?}"),
        }
    }

    #[test]
    fn keeps_the_reason_trimmed() {
        let reason = NotChargedReason::parse("  Combinado com o dono.  ").unwrap();

        assert_eq!(reason.as_str(), "Combinado com o dono.");
    }

    #[test]
    fn accepts_exactly_ten_and_two_hundred_characters() {
        assert!(NotChargedReason::parse("0123456789").is_ok());
        assert!(NotChargedReason::parse(&"é".repeat(200)).is_ok());
    }

    #[test]
    fn rejects_a_reason_under_ten_characters_after_trimming() {
        assert_eq!(
            message(NotChargedReason::parse("   curto    ")),
            REASON_TOO_SHORT
        );
    }

    #[test]
    fn rejects_a_reason_padded_to_ten_with_unicode_spaces() {
        for padding in [
            '\u{00a0}', '\u{2003}', '\u{3000}', '\u{200b}', '\u{feff}', '\u{180e}', '\u{202f}',
            '\u{205f}', '\u{2060}', '\u{200d}',
        ] {
            let text = format!("{padding}{padding}abcdefg{padding}{padding}");
            assert_eq!(message(NotChargedReason::parse(&text)), REASON_TOO_SHORT);
        }
    }

    #[test]
    fn rejects_a_reason_over_two_hundred_characters() {
        assert_eq!(
            message(NotChargedReason::parse(&"a".repeat(201))),
            REASON_TOO_LONG
        );
    }

    #[test]
    fn rejects_control_bidi_and_line_separator_characters_anywhere() {
        for refused in [
            '\n', '\t', '\u{0000}', '\u{007f}', '\u{0085}', '\u{009f}', '\u{2028}', '\u{2029}',
            '\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}',
        ] {
            let text = format!("Combinado com{refused} o dono.");
            assert_eq!(message(NotChargedReason::parse(&text)), REASON_CONTROL);
        }
    }

    #[test]
    fn the_reversal_asks_for_the_reason_of_the_reversal() {
        assert_eq!(
            message(NotChargedReason::parse_reversal("curto")),
            REVERSAL_REASON_TOO_SHORT
        );
    }
}
