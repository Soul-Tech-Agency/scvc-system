use shared_kernel::DomainError;

const LENGTH: usize = 44;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AccessKey(String);

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "access_key",
        message: message.to_string(),
    }
}

pub fn check_digit(digits: &[u8]) -> u8 {
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(index, digit)| u32::from(digit - b'0') * (2 + (index as u32 % 8)))
        .sum();
    match sum % 11 {
        0 | 1 => 0,
        remainder => (11 - remainder) as u8,
    }
}

impl AccessKey {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let value: String = input
            .chars()
            .filter(|character| !character.is_whitespace() && *character != '.')
            .collect();
        if value.is_empty() {
            return Err(invalid("Informe a chave de acesso."));
        }
        if value.len() != LENGTH || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(invalid("A chave de acesso tem 44 números."));
        }
        let bytes = value.as_bytes();
        if check_digit(&bytes[..LENGTH - 1]) != bytes[LENGTH - 1] - b'0' {
            return Err(invalid("Chave de acesso inválida. Confira os números."));
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = "35260512345678000199550010000000011123456784";

    fn message_of(input: &str) -> String {
        match AccessKey::new(input) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "access_key");
                message
            }
            other => panic!("expected an invalid key, got {other:?}"),
        }
    }

    #[test]
    fn accepts_forty_four_digits_whose_last_one_checks_the_others() {
        let key = AccessKey::new(VALID).unwrap();

        assert_eq!(key.as_str(), VALID);
    }

    #[test]
    fn computes_the_check_digit_with_weights_two_to_nine_from_the_right() {
        assert_eq!(check_digit(&VALID.as_bytes()[..43]), 4);
        assert_eq!(check_digit(b"1"), 9);
        assert_eq!(check_digit(b"11"), 6);
        assert_eq!(check_digit(b"00000000"), 0);
        assert_eq!(check_digit(b"5"), 1);
    }

    #[test]
    fn a_remainder_of_zero_or_one_gives_zero() {
        assert_eq!(check_digit(b"3"), 5);
        assert_eq!(check_digit(b"6"), 0);
        assert_eq!(check_digit(b"0"), 0);
    }

    #[test]
    fn cleans_the_spaces_and_dots_of_a_paste() {
        let spaced = VALID
            .as_bytes()
            .chunks(4)
            .map(|chunk| std::str::from_utf8(chunk).unwrap())
            .collect::<Vec<_>>()
            .join(" ");

        assert_eq!(AccessKey::new(&spaced).unwrap().as_str(), VALID);
    }

    #[test]
    fn rejects_a_wrong_check_digit() {
        let wrong = format!("{}1", &VALID[..43]);

        assert_eq!(
            message_of(&wrong),
            "Chave de acesso inválida. Confira os números."
        );
    }

    #[test]
    fn rejects_a_key_without_forty_four_digits() {
        assert_eq!(
            message_of(&VALID[..43]),
            "A chave de acesso tem 44 números."
        );
        assert_eq!(
            message_of(&format!("{}A", &VALID[..43])),
            "A chave de acesso tem 44 números."
        );
        assert_eq!(message_of("  "), "Informe a chave de acesso.");
    }
}
