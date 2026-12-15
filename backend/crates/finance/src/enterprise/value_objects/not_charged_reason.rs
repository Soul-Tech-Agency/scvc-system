use shared_kernel::DomainError;

use crate::enterprise::value_objects::offset_reason::{NOT_CHARGED_REASON, REVERSAL_REASON};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotChargedReason(String);

impl NotChargedReason {
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        NOT_CHARGED_REASON.check(text).map(Self)
    }

    pub fn parse_reversal(text: &str) -> Result<Self, DomainError> {
        REVERSAL_REASON.check(text).map(Self)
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
            NOT_CHARGED_REASON.short
        );
    }

    #[test]
    fn rejects_a_reason_padded_to_ten_with_unicode_spaces() {
        for padding in [
            '\u{00a0}', '\u{2003}', '\u{3000}', '\u{202f}', '\u{205f}', '\u{1680}',
        ] {
            let text = format!("{padding}{padding}abcdefg{padding}{padding}");
            assert_eq!(
                message(NotChargedReason::parse(&text)),
                NOT_CHARGED_REASON.short
            );
        }
    }

    #[test]
    fn rejects_a_reason_over_two_hundred_characters() {
        assert_eq!(
            message(NotChargedReason::parse(&"a".repeat(201))),
            NOT_CHARGED_REASON.too_long
        );
    }

    #[test]
    fn rejects_control_bidi_and_line_separator_characters_anywhere() {
        for refused in [
            '\n', '\t', '\u{0000}', '\u{007f}', '\u{0085}', '\u{009f}', '\u{2028}', '\u{2029}',
            '\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}', '\u{200b}', '\u{200d}', '\u{2060}',
            '\u{feff}', '\u{180e}',
        ] {
            let text = format!("Combinado com{refused} o dono.");
            assert_eq!(
                message(NotChargedReason::parse(&text)),
                NOT_CHARGED_REASON.invalid
            );
        }
    }

    #[test]
    fn the_reversal_asks_for_the_reason_of_the_reversal() {
        assert_eq!(
            message(NotChargedReason::parse_reversal("curto")),
            REVERSAL_REASON.short
        );
    }
}
