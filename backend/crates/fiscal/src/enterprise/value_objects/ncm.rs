use shared_kernel::DomainError;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Ncm(String);

impl Ncm {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let value: String = input
            .chars()
            .filter(|character| !character.is_whitespace() && *character != '.')
            .collect();
        if value.len() != 8 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(DomainError::Invalid {
                field: "ncm",
                message: "O NCM tem 8 números.".to_string(),
            });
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

    #[test]
    fn takes_eight_digits_with_or_without_dots() {
        assert_eq!(Ncm::new("1005.90.10").unwrap().as_str(), "10059010");
        assert_eq!(Ncm::new("12019000").unwrap().as_str(), "12019000");
    }

    #[test]
    fn rejects_anything_but_eight_digits() {
        for input in ["", "1005901", "100590100", "1005901A"] {
            assert!(matches!(
                Ncm::new(input),
                Err(DomainError::Invalid { field: "ncm", .. })
            ));
        }
    }
}
