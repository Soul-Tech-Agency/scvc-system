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
    fn lowercases_and_removes_accents() {
        assert_eq!(
            NormalizedName::new("JOÃO Conceição").as_str(),
            "joao conceicao"
        );
    }

    #[test]
    fn removes_punctuation() {
        assert_eq!(
            NormalizedName::new("D'Ávila & Filhos, Ltda.").as_str(),
            "davila filhos ltda"
        );
    }

    #[test]
    fn trims_and_collapses_spaces() {
        assert_eq!(
            NormalizedName::new("  Ana \t  Maria  ").as_str(),
            "ana maria"
        );
    }

    #[test]
    fn removes_like_wildcards() {
        assert_eq!(NormalizedName::new("50%_off\\").as_str(), "50off");
    }

    #[test]
    fn only_punctuation_is_empty() {
        assert!(NormalizedName::new(" .-/ ").is_empty());
    }

    #[test]
    fn keeps_digits_and_other_scripts_letters() {
        assert_eq!(
            NormalizedName::new("Fazenda 2 Irmãos").as_str(),
            "fazenda 2 irmaos"
        );
    }

    #[test]
    fn the_cedilla_and_every_tilde_lose_their_marks() {
        assert_eq!(
            NormalizedName::new("AÇÃO ÕES ÜBER").as_str(),
            "acao oes uber"
        );
    }

    #[test]
    fn a_name_already_decomposed_normalizes_the_same() {
        assert_eq!(
            NormalizedName::new("Joa\u{0303}o").as_str(),
            NormalizedName::new("João").as_str()
        );
    }

    #[test]
    fn symbols_are_dropped_and_the_spaces_around_them_collapse() {
        assert_eq!(
            NormalizedName::new("Silva - & - Filhos").as_str(),
            "silva filhos"
        );
    }

    #[test]
    fn an_empty_input_is_empty() {
        assert!(NormalizedName::new("").is_empty());
    }
}
