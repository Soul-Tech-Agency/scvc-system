use std::fmt;

use crate::error::DomainError;

const BRAZIL: &str = "55";

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Phone(String);

impl Phone {
    pub fn new(value: &str) -> Result<Self, DomainError> {
        let trimmed = value.trim();
        let (international, rest) = match trimmed.strip_prefix('+') {
            Some(rest) => (true, rest),
            None => (false, trimmed),
        };

        let mut digits = String::with_capacity(15);
        for character in rest.chars() {
            if character.is_ascii_digit() {
                digits.push(character);
            } else if !matches!(character, ' ' | '(' | ')' | '-' | '.') {
                return Err(invalid());
            }
        }

        let number = if international {
            digits
        } else if is_brazilian_national(&digits) {
            format!("{BRAZIL}{digits}")
        } else {
            return Err(invalid());
        };

        if !is_valid_e164(&number) {
            return Err(invalid());
        }

        Ok(Self(format!("+{number}")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Phone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Phone([redacted])")
    }
}

impl fmt::Display for Phone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn invalid() -> DomainError {
    DomainError::invalid("phone", "Telefone inválido.")
}

fn is_brazilian_national(digits: &str) -> bool {
    matches!(digits.len(), 10 | 11) && !digits.starts_with('0')
}

fn is_valid_e164(number: &str) -> bool {
    if !(8..=15).contains(&number.len()) || number.starts_with('0') {
        return false;
    }
    match number.strip_prefix(BRAZIL) {
        Some(national) => is_brazilian_national(national),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_hides_the_value() {
        let output = format!("{:?}", Phone::new("+5514999999999").unwrap());

        assert!(!output.contains("5514999999999"));
    }

    fn normalized(value: &str) -> Option<String> {
        Phone::new(value)
            .ok()
            .map(|phone| phone.as_str().to_string())
    }

    fn is_invalid(value: &str) -> bool {
        matches!(
            Phone::new(value),
            Err(DomainError::Invalid { field: "phone", .. })
        )
    }

    #[test]
    fn keeps_e164() {
        assert_eq!(
            normalized("+5514999999999").as_deref(),
            Some("+5514999999999")
        );
    }

    #[test]
    fn removes_mask() {
        assert_eq!(
            normalized("+55 (14) 99999-9999").as_deref(),
            Some("+5514999999999")
        );
    }

    #[test]
    fn adds_brazil_code_to_mobile_without_country_code() {
        assert_eq!(
            normalized("(14) 99999-9999").as_deref(),
            Some("+5514999999999")
        );
    }

    #[test]
    fn adds_brazil_code_to_landline_without_country_code() {
        assert_eq!(normalized("14 3333-4444").as_deref(), Some("+551433334444"));
    }

    #[test]
    fn keeps_foreign_numbers() {
        assert_eq!(
            normalized("+1 415 555 2671").as_deref(),
            Some("+14155552671")
        );
    }

    #[test]
    fn rejects_national_number_with_wrong_length() {
        assert!(is_invalid("9999-9999"));
        assert!(is_invalid("149999999999"));
    }

    #[test]
    fn rejects_national_number_starting_with_zero() {
        assert!(is_invalid("014999999999"));
        assert!(is_invalid("0149999999"));
    }

    #[test]
    fn rejects_brazilian_e164_with_wrong_length() {
        assert!(is_invalid("+55149999999"));
        assert!(is_invalid("+55149999999999"));
    }

    #[test]
    fn rejects_e164_too_long() {
        assert!(is_invalid("+1234567890123456"));
    }

    #[test]
    fn rejects_e164_too_short() {
        assert!(is_invalid("+1234567"));
    }

    #[test]
    fn rejects_country_code_starting_with_zero() {
        assert!(is_invalid("+0414999999999"));
    }

    #[test]
    fn rejects_letters() {
        assert!(is_invalid("(14) 9999A-9999"));
    }

    #[test]
    fn rejects_plus_in_the_middle() {
        assert!(is_invalid("14+999999999"));
    }

    #[test]
    fn rejects_empty() {
        assert!(is_invalid(""));
        assert!(is_invalid("+"));
    }
}
