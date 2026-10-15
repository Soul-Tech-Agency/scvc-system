use shared_kernel::DomainError;

const MAX_LENGTH: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Plate(String);

impl Plate {
    pub fn normalize(input: &str) -> String {
        input
            .chars()
            .filter(|character| character.is_alphanumeric())
            .flat_map(char::to_uppercase)
            .collect()
    }

    pub fn parse(field: &'static str, input: &str) -> Result<Option<Self>, DomainError> {
        let normalized = Self::normalize(input);
        if normalized.is_empty() {
            return Ok(None);
        }
        if normalized.chars().count() > MAX_LENGTH {
            return Err(DomainError::Invalid {
                field,
                message: "A placa deve ter no máximo 200 caracteres.".to_string(),
            });
        }
        Ok(Some(Self(normalized)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plate(input: &str) -> Option<String> {
        Plate::parse("tractor_plate", input)
            .unwrap()
            .map(|plate| plate.as_str().to_string())
    }

    #[test]
    fn keeps_only_letters_and_digits_in_uppercase() {
        assert_eq!(plate(" abc-1d23 ").as_deref(), Some("ABC1D23"));
        assert_eq!(plate("ABC.1234").as_deref(), Some("ABC1234"));
        assert_eq!(plate("abc\t12/34").as_deref(), Some("ABC1234"));
    }

    #[test]
    fn has_no_country_format_check() {
        assert_eq!(plate("AB 123 CD").as_deref(), Some("AB123CD"));
    }

    #[test]
    fn a_plate_left_empty_is_absent() {
        assert_eq!(plate(" - . "), None);
        assert_eq!(plate(""), None);
    }

    #[test]
    fn rejects_more_than_two_hundred_characters_on_its_field() {
        assert!(plate(&"A".repeat(200)).is_some());
        assert!(matches!(
            Plate::parse("trailer_plates", &"A".repeat(201)),
            Err(DomainError::Invalid {
                field: "trailer_plates",
                ..
            })
        ));
    }
}
