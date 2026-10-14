use crate::error::DomainError;

const BRAZIL_CODE: &str = "55";
const E164_MIN_DIGITS: usize = 8;
const E164_MAX_DIGITS: usize = 15;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Phone(String);

impl Phone {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let compact: String = input
            .chars()
            .filter(|character| !matches!(character, ' ' | '(' | ')' | '-' | '.'))
            .collect();

        let digits = match compact.strip_prefix('+') {
            Some(international) => international.to_string(),
            None if is_brazilian_national(&compact) => format!("{BRAZIL_CODE}{compact}"),
            None => return Err(invalid()),
        };

        if !is_valid_e164(&digits) {
            return Err(invalid());
        }

        if let Some(national) = digits.strip_prefix(BRAZIL_CODE)
            && !is_brazilian_national(national)
        {
            return Err(invalid());
        }

        Ok(Self(format!("+{digits}")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn invalid() -> DomainError {
    DomainError::Invalid {
        field: "phone",
        message: "Telefone inválido.".to_string(),
    }
}

fn is_valid_e164(digits: &str) -> bool {
    (E164_MIN_DIGITS..=E164_MAX_DIGITS).contains(&digits.len())
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && !digits.starts_with('0')
}

fn is_brazilian_national(digits: &str) -> bool {
    matches!(digits.len(), 10 | 11)
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && !digits.starts_with('0')
        && digits.as_bytes()[1] != b'0'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_invalid(input: &str) {
        assert!(
            matches!(
                Phone::new(input),
                Err(DomainError::Invalid { field: "phone", .. })
            ),
            "{input} should be invalid"
        );
    }

    #[test]
    fn keeps_a_number_in_e164() {
        assert_eq!(
            Phone::new("+5514999999999").unwrap().as_str(),
            "+5514999999999"
        );
    }

    #[test]
    fn adds_the_brazilian_code_to_a_mobile_number_without_it() {
        assert_eq!(
            Phone::new("(14) 99999-9999").unwrap().as_str(),
            "+5514999999999"
        );
    }

    #[test]
    fn adds_the_brazilian_code_to_a_landline_without_it() {
        assert_eq!(
            Phone::new("14 3333-4444").unwrap().as_str(),
            "+551433334444"
        );
    }

    #[test]
    fn removes_the_mask_of_an_international_number() {
        assert_eq!(
            Phone::new("+55 (14) 99999-9999").unwrap().as_str(),
            "+5514999999999"
        );
        assert_eq!(
            Phone::new("+1 (415) 555-2671").unwrap().as_str(),
            "+14155552671"
        );
    }

    #[test]
    fn rejects_a_number_without_country_code_that_is_not_brazilian() {
        assert_invalid("999999999");
        assert_invalid("415555267100");
        assert_invalid("014999999999");
    }

    #[test]
    fn rejects_an_area_code_with_zero() {
        assert_invalid("(01) 99999-9999");
        assert_invalid("(10) 99999-9999");
        assert_invalid("+5501999999999");
    }

    #[test]
    fn rejects_a_brazilian_number_of_the_wrong_length() {
        assert_invalid("+55149999999999");
        assert_invalid("+55149999999");
    }

    #[test]
    fn rejects_letters_and_symbols() {
        assert_invalid("(14) 9999A-9999");
        assert_invalid("+55#14999999999");
    }

    #[test]
    fn rejects_an_international_number_out_of_e164_length() {
        assert_invalid("+1234567");
        assert_invalid("+1234567890123456");
    }

    #[test]
    fn accepts_the_shortest_and_the_longest_e164_numbers() {
        assert_eq!(Phone::new("+12345678").unwrap().as_str(), "+12345678");
        assert_eq!(
            Phone::new("+123456789012345").unwrap().as_str(),
            "+123456789012345"
        );
    }

    #[test]
    fn rejects_an_international_number_starting_with_zero() {
        assert_invalid("+0123456789");
    }

    #[test]
    fn phones_written_with_and_without_mask_or_country_code_are_equal() {
        let expected = Phone::new("+5514999999999").unwrap();

        assert_eq!(Phone::new("(14) 99999-9999").unwrap(), expected);
        assert_eq!(Phone::new("14999999999").unwrap(), expected);
        assert_eq!(Phone::new("+55 14 99999-9999").unwrap(), expected);
        assert_eq!(Phone::new("+55.14.99999.9999").unwrap(), expected);
    }

    #[test]
    fn error_message_is_in_pt_br() {
        match Phone::new("abc") {
            Err(DomainError::Invalid { message, .. }) => assert_eq!(message, "Telefone inválido."),
            other => panic!("expected invalid phone, got {other:?}"),
        }
    }

    #[test]
    fn rejects_an_empty_value() {
        assert_invalid("");
        assert_invalid("+");
    }
}
