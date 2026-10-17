use shared_kernel::DomainError;

const MAX_LENGTH: usize = 30;
const MIN_DIGITS: usize = 3;
const MAX_DIGITS: usize = 18;

const NUMBER_MISSING: &str = "Informe o número do contrato.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractNumber(String);

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "number",
        message: message.to_string(),
    }
}

fn is_digits(text: &str) -> bool {
    text.chars().all(|character| character.is_ascii_digit())
}

impl ContractNumber {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let text = input.trim();
        if text.is_empty() {
            return Err(invalid(NUMBER_MISSING));
        }
        if text.chars().any(char::is_control) {
            return Err(invalid("O número do contrato tem caracteres inválidos."));
        }
        if text.chars().count() > MAX_LENGTH {
            return Err(invalid(
                "O número do contrato deve ter no máximo 30 caracteres.",
            ));
        }
        Ok(Self(text.to_string()))
    }

    pub fn missing() -> DomainError {
        invalid(NUMBER_MISSING)
    }

    pub fn following(highest: Option<i64>, year: i32) -> Self {
        let sequence = highest.unwrap_or(0).saturating_add(1);
        Self(format!("{sequence:03}/{year}"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn sequence_in(&self, year: i32) -> Option<i64> {
        let (sequence, number_year) = self.0.split_once('/')?;
        let in_format = (MIN_DIGITS..=MAX_DIGITS).contains(&sequence.len())
            && is_digits(sequence)
            && number_year.len() == 4
            && is_digits(number_year);
        if !in_format || number_year.parse::<i32>().ok()? != year {
            return None;
        }
        sequence.parse().ok()
    }

    #[cfg(test)]
    pub fn same_as(&self, other: &str) -> bool {
        self.0.to_lowercase() == other.trim().to_lowercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message_of(result: Result<ContractNumber, DomainError>) -> String {
        match result {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "number");
                message
            }
            other => panic!("expected an invalid number, got {other:?}"),
        }
    }

    #[test]
    fn trims_the_typed_number() {
        assert_eq!(
            ContractNumber::new(" 004/2026 ").unwrap().as_str(),
            "004/2026"
        );
    }

    #[test]
    fn rejects_an_empty_number() {
        assert_eq!(
            message_of(ContractNumber::new("   ")),
            "Informe o número do contrato."
        );
    }

    #[test]
    fn rejects_control_characters() {
        assert_eq!(
            message_of(ContractNumber::new("004\n2026")),
            "O número do contrato tem caracteres inválidos."
        );
    }

    #[test]
    fn rejects_every_kind_of_control_character() {
        for text in [
            "004\t2026",
            "004\r2026",
            "004\u{7}2026",
            "004\u{7f}2026",
            "\u{0}",
        ] {
            assert_eq!(
                message_of(ContractNumber::new(text)),
                "O número do contrato tem caracteres inválidos.",
                "{text:?}"
            );
        }
    }

    #[test]
    fn keeps_the_inner_spaces_and_the_case_of_what_was_typed() {
        assert_eq!(
            ContractNumber::new("  Ct 7781/A  ").unwrap().as_str(),
            "Ct 7781/A"
        );
    }

    #[test]
    fn the_length_counts_characters_after_the_trim() {
        let padded = format!("  {}  ", "1".repeat(30));

        assert_eq!(ContractNumber::new(&padded).unwrap().as_str().len(), 30);
        assert!(ContractNumber::new(&format!(" {} ", "1".repeat(31))).is_err());
    }

    #[test]
    fn accepts_thirty_characters_and_rejects_more() {
        assert!(ContractNumber::new(&"ã".repeat(30)).is_ok());
        assert_eq!(
            message_of(ContractNumber::new(&"1".repeat(31))),
            "O número do contrato deve ter no máximo 30 caracteres."
        );
    }

    #[test]
    fn the_next_number_has_at_least_three_digits_and_the_year() {
        assert_eq!(ContractNumber::following(None, 2027).as_str(), "001/2027");
        assert_eq!(
            ContractNumber::following(Some(4), 2026).as_str(),
            "005/2026"
        );
        assert_eq!(
            ContractNumber::following(Some(999), 2026).as_str(),
            "1000/2026"
        );
    }

    #[test]
    fn only_a_number_in_the_system_format_of_that_year_has_a_sequence() {
        let sequence = |text: &str| ContractNumber::new(text).unwrap().sequence_in(2026);

        assert_eq!(sequence("004/2026"), Some(4));
        assert_eq!(sequence("1000/2026"), Some(1000));
        assert_eq!(sequence("004/2025"), None);
        assert_eq!(sequence("04/2026"), None);
        assert_eq!(sequence("CT-7781"), None);
        assert_eq!(sequence("A04/2026"), None);
        assert_eq!(sequence("004/2026/1"), None);
        assert_eq!(sequence("004/26"), None);
        assert_eq!(sequence(&format!("{}/2026", "9".repeat(19))), None);
    }

    #[test]
    fn the_sequence_has_between_three_and_eighteen_digits_and_the_year_exactly_four() {
        let sequence = |text: &str| ContractNumber::new(text).unwrap().sequence_in(2026);

        assert_eq!(sequence("000/2026"), Some(0));
        assert_eq!(
            sequence(&format!("{}/2026", "9".repeat(18))),
            Some(i64::pow(10, 18) - 1)
        );
        assert_eq!(sequence("04/2026"), None);
        assert_eq!(sequence("004/02026"), None);
        assert_eq!(sequence("004/ 2026"), None);
        assert_eq!(sequence("-04/2026"), None);
        assert_eq!(sequence("٠٠٤/2026"), None);
        assert_eq!(sequence(" 004/2026 "), Some(4));
    }

    #[test]
    fn a_sequence_never_overflows_the_next_number() {
        assert_eq!(
            ContractNumber::following(Some(0), 2026).as_str(),
            "001/2026"
        );
        assert!(
            ContractNumber::following(Some(i64::MAX), 2026)
                .as_str()
                .ends_with("/2026")
        );
    }

    #[test]
    fn compares_without_case_and_outer_spaces() {
        let number = ContractNumber::new("CT-7781").unwrap();

        assert!(number.same_as(" ct-7781 "));
        assert!(!number.same_as("CT-7782"));
    }
}
