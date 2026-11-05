use shared_kernel::DomainError;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

const MAX_LENGTH: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostCenterName {
    name: String,
    key: String,
}

impl CostCenterName {
    pub fn new(value: &str) -> Result<Self, DomainError> {
        let name = value.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() || name.chars().count() > MAX_LENGTH {
            return Err(DomainError::Invalid {
                field: "name",
                message: format!(
                    "Informe o nome do centro de custo, com até {MAX_LENGTH} caracteres."
                ),
            });
        }
        let key = Self::key(&name);
        Ok(Self { name, key })
    }

    pub fn restore(name: String, key: String) -> Self {
        Self { name, key }
    }

    /// The single normalization of a cost-center name: trimmed, inner spaces collapsed, accents
    /// removed and lower-cased. Changing it requires a backfill migration of `name_key`.
    pub fn key(value: &str) -> String {
        value
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .nfd()
            .filter(|character| !is_combining_mark(*character))
            .collect::<String>()
            .to_lowercase()
    }

    pub fn as_str(&self) -> &str {
        &self.name
    }

    pub fn key_str(&self) -> &str {
        &self.key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_differ_only_in_spaces_case_or_accents_share_a_key() {
        let keys: Vec<String> = ["Silo 3", " silo  3 ", "SÍLO 3", "Sílo\t3"]
            .iter()
            .map(|name| CostCenterName::new(name).unwrap().key_str().to_string())
            .collect();

        assert!(keys.iter().all(|key| key == "silo 3"), "{keys:?}");
    }

    #[test]
    fn keeps_the_name_as_typed_with_spaces_collapsed() {
        let name = CostCenterName::new("  Colheitadeira   JD S680 ").unwrap();

        assert_eq!(name.as_str(), "Colheitadeira JD S680");
        assert_eq!(name.key_str(), "colheitadeira jd s680");
        assert_eq!(CostCenterName::key("Talhão Açude"), "talhao acude");
    }

    #[test]
    fn refuses_a_blank_or_long_name() {
        assert!(CostCenterName::new("   ").is_err());
        assert!(CostCenterName::new(&"a".repeat(81)).is_err());
        assert!(CostCenterName::new(&"a".repeat(80)).is_ok());
    }
}
