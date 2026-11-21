use std::fmt;

use crate::error::DomainError;

const MAX_LENGTH: usize = 254;

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Email(String);

impl Email {
    pub fn new(value: &str) -> Result<Self, DomainError> {
        let normalized = value.trim().to_lowercase();
        if !is_valid(&normalized) {
            return Err(DomainError::invalid("email", "E-mail inválido."));
        }
        Ok(Self(normalized))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Email {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Email([redacted])")
    }
}

impl fmt::Display for Email {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn is_valid(value: &str) -> bool {
    if value.len() > MAX_LENGTH || value.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.contains('@')
        && domain.contains('.')
        && domain.split('.').all(|label| !label.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_hides_the_value() {
        let output = format!("{:?}", Email::new("ana@example.com").unwrap());

        assert!(!output.contains("ana"));
    }

    fn is_invalid(value: &str) -> bool {
        matches!(
            Email::new(value),
            Err(DomainError::Invalid { field: "email", .. })
        )
    }

    #[test]
    fn trims_and_lowercases() {
        let email = Email::new("  Ana.Silva@Example.COM ").ok();

        assert_eq!(
            email.as_ref().map(Email::as_str),
            Some("ana.silva@example.com")
        );
    }

    #[test]
    fn rejects_missing_at() {
        assert!(is_invalid("ana.example.com"));
    }

    #[test]
    fn rejects_more_than_one_at() {
        assert!(is_invalid("ana@silva@example.com"));
    }

    #[test]
    fn rejects_empty_local_part() {
        assert!(is_invalid("@example.com"));
    }

    #[test]
    fn rejects_domain_without_dot() {
        assert!(is_invalid("ana@example"));
    }

    #[test]
    fn rejects_empty_domain_labels() {
        assert!(is_invalid("ana@.example.com"));
        assert!(is_invalid("ana@example.com."));
        assert!(is_invalid("ana@example..com"));
    }

    #[test]
    fn rejects_inner_whitespace() {
        assert!(is_invalid("ana silva@example.com"));
    }

    #[test]
    fn rejects_empty() {
        assert!(is_invalid("   "));
    }

    #[test]
    fn rejects_too_long() {
        let value = format!("{}@example.com", "a".repeat(250));

        assert!(is_invalid(&value));
    }
}
