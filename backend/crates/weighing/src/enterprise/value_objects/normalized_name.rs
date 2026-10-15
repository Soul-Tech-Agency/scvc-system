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
    fn drops_accents_case_and_punctuation_and_collapses_spaces() {
        assert_eq!(
            NormalizedName::new("  MARCO   ANTÔNIO, Jr. ").as_str(),
            "marco antonio jr"
        );
    }

    #[test]
    fn like_wildcards_never_survive() {
        assert!(NormalizedName::new("%_").is_empty());
    }
}
