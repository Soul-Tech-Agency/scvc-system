use std::fmt;

use shared_kernel::DomainError;

#[derive(Clone, PartialEq, Eq)]
pub struct Code(String);

impl Code {
    pub fn new(value: &str) -> Result<Self, DomainError> {
        let value = value.trim();
        if value.is_empty() || value.chars().any(char::is_control) {
            return Err(DomainError::Invalid {
                field: "code",
                message: "Código inválido.".to_string(),
            });
        }

        Ok(Self(value.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Code {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Code([redacted])")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_code_without_surrounding_spaces() {
        assert_eq!(Code::new(" 123456 ").unwrap().as_str(), "123456");
    }

    #[test]
    fn rejects_an_empty_code() {
        for value in ["", "   "] {
            assert!(matches!(
                Code::new(value),
                Err(DomainError::Invalid { field: "code", .. })
            ));
        }
    }

    #[test]
    fn rejects_control_characters() {
        assert!(Code::new("123\n456").is_err());
    }

    #[test]
    fn never_shows_the_code_in_debug_output() {
        let debug = format!("{:?}", Code::new("123456").unwrap());

        assert!(!debug.contains("123456"));
    }
}
