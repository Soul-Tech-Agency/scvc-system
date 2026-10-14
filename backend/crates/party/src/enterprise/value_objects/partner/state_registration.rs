use shared_kernel::DomainError;

const EXEMPT: &str = "ISENTO";
const MAX_DIGITS: usize = 14;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateRegistration(String);

impl StateRegistration {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let value: String = input
            .chars()
            .filter(|character| !matches!(character, '.' | '-' | '/' | ' '))
            .collect::<String>()
            .to_uppercase();

        let is_digits = !value.is_empty()
            && value.len() <= MAX_DIGITS
            && value.bytes().all(|byte| byte.is_ascii_digit());

        if value == EXEMPT || is_digits {
            Ok(Self(value))
        } else {
            Err(DomainError::Invalid {
                field: "state_registration",
                message: "Inscrição estadual inválida: informe só os números ou ISENTO."
                    .to_string(),
            })
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_digits_of_a_masked_registration() {
        assert_eq!(
            StateRegistration::new("110.042.490.114").unwrap().as_str(),
            "110042490114"
        );
    }

    #[test]
    fn accepts_exempt_in_any_case() {
        assert_eq!(
            StateRegistration::new(" isento ").unwrap().as_str(),
            "ISENTO"
        );
    }

    #[test]
    fn rejects_letters() {
        assert!(matches!(
            StateRegistration::new("12A45"),
            Err(DomainError::Invalid {
                field: "state_registration",
                ..
            })
        ));
    }

    #[test]
    fn rejects_an_empty_registration() {
        assert!(StateRegistration::new(" - ").is_err());
    }

    #[test]
    fn rejects_more_than_fourteen_digits() {
        assert!(StateRegistration::new("12345678901234").is_ok());
        assert!(StateRegistration::new("123456789012345").is_err());
    }

    #[test]
    fn accepts_one_to_fourteen_digits() {
        assert_eq!(StateRegistration::new("0").unwrap().as_str(), "0");
        assert_eq!(
            StateRegistration::new("12345678901234").unwrap().as_str(),
            "12345678901234"
        );
    }

    #[test]
    fn strips_the_usual_mask_characters() {
        assert_eq!(
            StateRegistration::new("110.042-490/114 ").unwrap().as_str(),
            "110042490114"
        );
    }

    #[test]
    fn rejects_text_that_is_not_the_exempt_word() {
        for input in ["ISENTA", "ISENTO1", "NAO", "1234A", "12,34", "١٢٣"] {
            assert!(StateRegistration::new(input).is_err(), "{input}");
        }
    }

    #[test]
    fn the_error_names_the_field_and_is_in_portuguese() {
        match StateRegistration::new("ABC") {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "state_registration");
                assert_eq!(
                    message,
                    "Inscrição estadual inválida: informe só os números ou ISENTO."
                );
            }
            other => panic!("expected invalid, got {other:?}"),
        }
    }
}
