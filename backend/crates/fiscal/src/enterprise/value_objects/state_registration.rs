use shared_kernel::DomainError;

const EXEMPT: &str = "ISENTO";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StateRegistration {
    Numeric(String),
    Exempt,
}

impl StateRegistration {
    pub fn read(input: Option<&str>) -> Result<Option<Self>, DomainError> {
        let Some(text) = input.map(str::trim).filter(|text| !text.is_empty()) else {
            return Ok(None);
        };
        if text.eq_ignore_ascii_case(EXEMPT) {
            return Ok(Some(Self::Exempt));
        }
        let digits: String = text
            .chars()
            .filter(|character| !matches!(character, '.' | '-' | '/' | ' '))
            .collect();
        if (2..=14).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return Ok(Some(Self::Numeric(digits)));
        }
        Err(DomainError::Invalid {
            field: "state_registration",
            message: "Inscrição estadual inválida: use só números, ou ISENTO.".to_string(),
        })
    }

    pub fn numeric(input: &str) -> Result<String, DomainError> {
        match Self::read(Some(input)) {
            Ok(Some(Self::Numeric(digits))) => Ok(digits),
            _ => Err(DomainError::Invalid {
                field: "state_registration",
                message: "Informe a inscrição estadual. Use só números.".to_string(),
            }),
        }
    }

    pub fn recipient_indicator(registration: Option<&StateRegistration>) -> u8 {
        match registration {
            Some(Self::Numeric(_)) => 1,
            Some(Self::Exempt) => 2,
            None => 9,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_digits_without_their_marks_and_isento_in_any_case() {
        assert_eq!(
            StateRegistration::read(Some("123.456.789-01")).unwrap(),
            Some(StateRegistration::Numeric("12345678901".to_string()))
        );
        assert_eq!(
            StateRegistration::read(Some(" isento ")).unwrap(),
            Some(StateRegistration::Exempt)
        );
        assert_eq!(StateRegistration::read(Some("  ")).unwrap(), None);
        assert_eq!(StateRegistration::read(None).unwrap(), None);
    }

    #[test]
    fn rejects_what_is_neither_digits_nor_isento() {
        assert!(StateRegistration::read(Some("P-0123")).is_err());
        assert!(StateRegistration::read(Some("1")).is_err());
    }

    #[test]
    fn the_recipient_indicator_comes_from_the_registration_alone() {
        let numeric = StateRegistration::Numeric("123456".to_string());

        assert_eq!(StateRegistration::recipient_indicator(Some(&numeric)), 1);
        assert_eq!(
            StateRegistration::recipient_indicator(Some(&StateRegistration::Exempt)),
            2
        );
        assert_eq!(StateRegistration::recipient_indicator(None), 9);
    }

    #[test]
    fn the_issuer_needs_a_numeric_registration() {
        assert_eq!(
            StateRegistration::numeric("90.123.456").unwrap(),
            "90123456"
        );
        assert!(StateRegistration::numeric("ISENTO").is_err());
        assert!(StateRegistration::numeric("").is_err());
    }
}
