use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedName(String);

impl NormalizedName {
    pub fn new(input: &str) -> Self {
        let cleaned: String = input
            .nfd()
            .flat_map(char::to_lowercase)
            .filter(|character| !is_combining_mark(*character))
            .filter(|character| character.is_alphanumeric() || character.is_whitespace())
            .collect();

        Self(cleaned.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_accents_case_and_punctuation() {
        assert_eq!(
            NormalizedName::new("  Óleo de MOTOR 15W-40 ").as_str(),
            "oleo de motor 15w40"
        );
    }

    #[test]
    fn like_wildcards_never_survive() {
        assert_eq!(NormalizedName::new("%_").as_str(), "");
        assert!(NormalizedName::new("%_").is_empty());
    }
}
