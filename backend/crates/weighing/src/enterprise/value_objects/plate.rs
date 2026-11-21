use shared_kernel::DomainError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plate(String);

impl Plate {
    pub(crate) fn new(value: &str, field: &'static str) -> Result<Self, DomainError> {
        let normalized: String = value
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .flat_map(char::to_uppercase)
            .collect();
        if normalized.is_empty() || !normalized.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(DomainError::invalid(field, "Placa inválida."));
        }
        Ok(Self(normalized))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_uppercase_letters_and_digits() {
        assert_eq!(
            Plate::new(" abc-1d 23 ", "tractor_plate").unwrap().as_str(),
            "ABC1D23"
        );
    }

    #[test]
    fn rejects_an_empty_plate_and_other_characters() {
        for value in ["", " - ", "AB/123"] {
            assert!(matches!(
                Plate::new(value, "trailer_plates"),
                Err(DomainError::Invalid {
                    field: "trailer_plates",
                    ..
                })
            ));
        }
    }
}
