use shared_kernel::DomainError;

pub const DEFAULT_UNIT: &str = "KG";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommercialUnit(String);

impl CommercialUnit {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let value = input.trim().to_uppercase();
        if value.is_empty()
            || value.chars().count() > 6
            || value.chars().any(|character| character.is_control())
        {
            return Err(DomainError::Invalid {
                field: "unit",
                message: "A unidade na nota deve ter de 1 a 6 caracteres.".to_string(),
            });
        }
        Ok(Self(value))
    }

    pub fn kilogram() -> Self {
        Self(DEFAULT_UNIT.to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_unit_in_capitals() {
        assert_eq!(CommercialUnit::new(" kg ").unwrap().as_str(), "KG");
        assert_eq!(CommercialUnit::kilogram().as_str(), "KG");
    }

    #[test]
    fn takes_one_to_six_characters_as_the_nfe_does() {
        assert!(CommercialUnit::new("SC60KG").is_ok());
        assert!(CommercialUnit::new("SACA60K").is_err());
        assert!(CommercialUnit::new("  ").is_err());
        assert!(CommercialUnit::new("K\tG").is_err());
    }
}
