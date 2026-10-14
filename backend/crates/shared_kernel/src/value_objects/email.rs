use crate::error::DomainError;

const MAX_LENGTH: usize = 254;
const MAX_LOCAL_LENGTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Email(String);

impl Email {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let value = input.trim().to_lowercase();

        if !is_valid(&value) {
            return Err(DomainError::Invalid {
                field: "email",
                message: "E-mail inválido.".to_string(),
            });
        }

        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_valid(value: &str) -> bool {
    if value.len() > MAX_LENGTH
        || value
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
    {
        return false;
    }

    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };

    !local.is_empty()
        && local.len() <= MAX_LOCAL_LENGTH
        && !domain.contains('@')
        && domain.contains('.')
        && domain.split('.').all(|label| !label.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_invalid(input: &str) {
        assert!(
            matches!(
                Email::new(input),
                Err(DomainError::Invalid { field: "email", .. })
            ),
            "{input} should be invalid"
        );
    }

    #[test]
    fn keeps_a_valid_email() {
        assert_eq!(
            Email::new("maria@example.com").unwrap().as_str(),
            "maria@example.com"
        );
    }

    #[test]
    fn trims_and_lowercases() {
        assert_eq!(
            Email::new("  Maria.Silva@Example.COM ").unwrap().as_str(),
            "maria.silva@example.com"
        );
    }

    #[test]
    fn rejects_without_at_sign() {
        assert_invalid("maria.example.com");
    }

    #[test]
    fn rejects_more_than_one_at_sign() {
        assert_invalid("maria@silva@example.com");
    }

    #[test]
    fn rejects_an_empty_local_part() {
        assert_invalid("@example.com");
    }

    #[test]
    fn rejects_a_domain_without_dot() {
        assert_invalid("maria@example");
    }

    #[test]
    fn rejects_an_empty_domain_label() {
        assert_invalid("maria@.example.com");
        assert_invalid("maria@example..com");
        assert_invalid("maria@example.com.");
    }

    #[test]
    fn rejects_inner_whitespace() {
        assert_invalid("maria silva@example.com");
    }

    #[test]
    fn rejects_an_empty_value() {
        assert_invalid("");
        assert_invalid("   ");
    }

    #[test]
    fn rejects_a_value_too_long() {
        let local = "a".repeat(64);
        let domain = format!("{}.com", "b".repeat(190));
        assert_invalid(&format!("{local}@{domain}"));
    }

    #[test]
    fn accepts_the_longest_value_and_the_longest_local_part() {
        let local = "a".repeat(64);
        let domain = format!("{}.com", "b".repeat(185));
        let value = format!("{local}@{domain}");

        assert_eq!(value.len(), 254);
        assert_eq!(Email::new(&value).unwrap().as_str(), value);
    }

    #[test]
    fn rejects_one_character_above_the_longest_value() {
        let local = "a".repeat(64);
        let domain = format!("{}.com", "b".repeat(186));
        let value = format!("{local}@{domain}");

        assert_eq!(value.len(), 255);
        assert_invalid(&value);
    }

    #[test]
    fn rejects_a_local_part_above_sixty_four_characters() {
        assert_invalid(&format!("{}@example.com", "a".repeat(65)));
    }

    #[test]
    fn emails_that_differ_only_in_case_and_spaces_are_equal() {
        assert_eq!(
            Email::new(" Maria@Example.com ").unwrap(),
            Email::new("maria@example.com").unwrap()
        );
    }

    #[test]
    fn error_message_is_in_pt_br() {
        match Email::new("maria") {
            Err(DomainError::Invalid { message, .. }) => assert_eq!(message, "E-mail inválido."),
            other => panic!("expected invalid email, got {other:?}"),
        }
    }

    #[test]
    fn rejects_control_characters() {
        assert_invalid("ana\u{0}@example.com");
        assert_invalid("ana@example.com\u{7}");
    }
}
