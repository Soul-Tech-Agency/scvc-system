use shared_kernel::DomainError;

pub const CARD_NUMBER_REFUSED: &str =
    "Não digite o número inteiro do cartão. Use só os 4 últimos dígitos.";
pub const CARD_NAME_REFUSED: &str =
    "O nome parece ter um número de cartão. Use só um apelido, como Cartão do João.";
pub const ACCOUNT_NAME_REFUSED: &str = "Este nome parece ter um número de cartão. Se for agência e conta, separe com letras: Ag 1234 CC 12345-6.";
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

fn digit_of(character: char) -> Option<u32> {
    match character {
        '\u{ff10}'..='\u{ff19}' => Some(u32::from(character) - 0xff10),
        _ => character.to_digit(10),
    }
}

fn joins_digits(character: char) -> bool {
    character.is_whitespace()
        || matches!(
            character,
            '-' | '.' | '_' | '\u{2010}'..='\u{2015}' | '\u{2212}'
        )
}

/// Whether a run of digits holds 13 to 19 digits that pass the card check digit: neighbouring
/// groups taken whole, the 16 digits that start at a group, 16 digits of a block of 17 to 19, or 13
/// to 19 of a longer block. Spaces, dashes, dots and underscores join groups, invisible characters
/// are ignored, and anything else, a slash included, ends the run.
fn holds_card_number(text: &str) -> bool {
    let text = text.replace(
        [
            '\u{ad}', '\u{200b}', '\u{200c}', '\u{200d}', '\u{2060}', '\u{feff}',
        ],
        "",
    );
    text.split(|character: char| digit_of(character).is_none() && !joins_digits(character))
        .any(|run| {
            let groups: Vec<Vec<u32>> = run
                .split(joins_digits)
                .map(|group| group.chars().filter_map(digit_of).collect::<Vec<u32>>())
                .filter(|group| !group.is_empty())
                .collect();
            let in_a_block = groups.iter().any(|group| {
                let sizes = match group.len() {
                    17..=19 => 16..=16,
                    20.. => 13..=19,
                    _ => return false,
                };
                sizes
                    .into_iter()
                    .any(|size| group.windows(size).any(passes_check_digit))
            });
            in_a_block
                || (0..groups.len()).any(|first| {
                    let digits = groups[first..].concat();
                    digits.get(..16).is_some_and(passes_check_digit)
                })
                || (0..groups.len()).any(|first| {
                    let mut digits = Vec::new();
                    groups[first..]
                        .iter()
                        .map_while(|group| {
                            digits.extend(group);
                            (digits.len() <= 19)
                                .then(|| digits.len() >= 13 && passes_check_digit(&digits))
                        })
                        .any(|found| found)
                })
        })
}

/// ADR 0053 D2: checked when a name is written, never when it is read.
pub fn check_no_card_number(
    field: &'static str,
    text: &str,
    refusal: &'static str,
) -> Result<(), DomainError> {
    if holds_card_number(text) {
        return Err(DomainError::Invalid {
            field,
            message: refusal.to_string(),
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
            check_no_card_number("name", NUMBER, CARD_NAME_REFUSED).unwrap_err(),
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
            "4111.1111.1111.1111",
            "4111_1111_1111_1111",
            "４１１１ １１１１ １１１１ １１１１",
            "4111 1111 1111 1111 12/28",
            "4111 1111 1111 1111 1228",
            "4111 1111 1111 1111 123",
            "4111111111111111 123",
            "Cartão 1 - 4111 1111 1111 1111",
            "2026 4111 1111 1111 1111",
            "000041111111111111110000",
            "4111111111111111123",
            "14111111111111111",
            "4111 1111 1111 11111228",
            "41111111 11111111228",
            "4111\u{200b}1111\u{ad}1111\u{2060}1111",
            "4111\u{200c}1111\u{200d}1111\u{feff}1111",
        ] {
            assert!(
                check_no_card_number("name", text, CARD_NAME_REFUSED).is_err(),
                "{text}"
            );
        }
    }

    #[test]
    fn accepts_what_is_no_card_number() {
        for text in [
            "Cartão Exemplo",
            "Banco 001 1234-5",
            "4111 1111 1111 1112",
            "3782822463100051",
            "12345678901234567",
            "411111111111",
            "11.222.333/0001-81",
            "(11) 90000-0000",
            "+55 11 90000-0000",
            "Ag. 0001 Conta 00012345-6",
            "Final 1111",
        ] {
            assert!(
                check_no_card_number("name", text, CARD_NAME_REFUSED).is_ok(),
                "{text}"
            );
        }
    }
}
