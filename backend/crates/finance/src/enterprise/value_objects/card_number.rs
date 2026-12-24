use shared_kernel::DomainError;

pub const CARD_NUMBER_REFUSED: &str =
    "Não digite o número inteiro do cartão. Use só os 4 últimos dígitos.";
const INVALID_LAST_DIGITS: &str = "Informe os 4 últimos dígitos do cartão.";

/// The last 4 digits of a card (ADR 0053 D2): the only part of its number that is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastDigits(String);

impl LastDigits {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let digits = input.trim();
        if digits.len() == 4 && digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return Ok(Self(digits.to_string()));
        }
        let typed = digits.chars().filter(char::is_ascii_digit).count();
        Err(DomainError::Invalid {
            field: "last_digits",
            message: if typed > 4 {
                CARD_NUMBER_REFUSED
            } else {
                INVALID_LAST_DIGITS
            }
            .to_string(),
        })
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn passes_check_digit(digits: &[u32]) -> bool {
    digits
        .iter()
        .rev()
        .enumerate()
        .map(|(index, digit)| match index % 2 {
            0 => *digit,
            _ => digit * 2 / 10 + digit * 2 % 10,
        })
        .sum::<u32>()
        .is_multiple_of(10)
}

/// Whether a text holds 13 to 19 digits in a row, spaces and dashes ignored, that pass the card
/// check digit.
fn holds_card_number(text: &str) -> bool {
    text.split(|character: char| {
        !character.is_ascii_digit()
            && !character.is_whitespace()
            && !matches!(character, '-' | '\u{2010}'..='\u{2015}' | '\u{2212}')
    })
    .any(|run| {
        let digits: Vec<u32> = run
            .chars()
            .filter_map(|character| character.to_digit(10))
            .collect();
        (13..=19).contains(&digits.len()) && passes_check_digit(&digits)
    })
}

/// ADR 0053 D2: checked when a name is written, never when it is read.
pub fn check_no_card_number(field: &'static str, text: &str) -> Result<(), DomainError> {
    if holds_card_number(text) {
        return Err(DomainError::Invalid {
            field,
            message: CARD_NUMBER_REFUSED.to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NUMBER: &str = "4111111111111111";

    #[test]
    fn takes_exactly_four_digits() {
        assert_eq!(LastDigits::new(" 0042 ").unwrap().as_str(), "0042");
        for refused in ["", "123", "12a4", "12345", NUMBER, "１２３４"] {
            assert!(LastDigits::new(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn a_refused_number_is_never_in_the_message() {
        for error in [
            LastDigits::new(NUMBER).unwrap_err(),
            check_no_card_number("name", NUMBER).unwrap_err(),
        ] {
            assert!(!format!("{error:?}").contains("4111"), "{error:?}");
        }
    }

    #[test]
    fn finds_a_number_written_with_spaces_dashes_or_text_around() {
        for text in [
            NUMBER,
            "4111 1111 1111 1111",
            "4111-1111-1111-1111",
            "4111\u{a0}1111\u{2013}1111 1111",
            "Cartão 4111 1111 1111 1111 da loja",
            "3782 822463 10005",
        ] {
            assert!(check_no_card_number("name", text).is_err(), "{text}");
        }
    }

    #[test]
    fn accepts_what_is_no_card_number() {
        for text in [
            "Cartão Exemplo",
            "Banco 001 1234-5",
            "4111 1111 1111 1112",
            "411111111111",
            "Final 1111",
        ] {
            assert!(check_no_card_number("name", text).is_ok(), "{text}");
        }
    }
}
