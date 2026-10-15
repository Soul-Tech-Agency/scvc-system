use shared_kernel::DomainError;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Cfop(String);

impl Cfop {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let value: String = input
            .chars()
            .filter(|character| !character.is_whitespace() && *character != '.')
            .collect();
        if value.len() != 4 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(DomainError::Invalid {
                field: "cfop",
                message: "O CFOP tem 4 números.".to_string(),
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
    fn takes_four_digits_with_or_without_a_dot() {
        assert_eq!(Cfop::new("5.101").unwrap().as_str(), "5101");
        assert_eq!(Cfop::new("6101").unwrap().as_str(), "6101");
    }

    #[test]
    fn rejects_anything_but_four_digits() {
        for input in ["", "510", "51010", "51A1"] {
            assert!(matches!(
                Cfop::new(input),
                Err(DomainError::Invalid { field: "cfop", .. })
            ));
        }
    }
}
