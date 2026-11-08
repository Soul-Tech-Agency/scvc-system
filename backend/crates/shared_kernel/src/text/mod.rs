use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

pub mod business_name;
pub fn normalize_for_search(input: &str) -> String {
    let cleaned: String = input
        .nfd()
        .flat_map(char::to_lowercase)
        .filter(|character| !is_combining_mark(*character))
        .filter(|character| character.is_alphanumeric() || character.is_whitespace())
        .collect();

    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowercases_and_removes_accents() {
        assert_eq!(normalize_for_search("JOÃO Conceição"), "joao conceicao");
    }

    #[test]
    fn removes_punctuation_and_like_wildcards() {
        assert_eq!(
            normalize_for_search("D'Ávila & Filhos, Ltda."),
            "davila filhos ltda"
        );
        assert_eq!(normalize_for_search("50%_off\\"), "50off");
    }

    #[test]
    fn trims_and_collapses_spaces() {
        assert_eq!(normalize_for_search("  Ana \t  Maria  "), "ana maria");
        assert_eq!(normalize_for_search("Silva - & - Filhos"), "silva filhos");
    }

    #[test]
    fn a_decomposed_input_normalizes_like_a_composed_one() {
        assert_eq!(
            normalize_for_search("Joa\u{0303}o"),
            normalize_for_search("João")
        );
        assert_eq!(normalize_for_search("AÇÃO ÕES ÜBER"), "acao oes uber");
    }

    #[test]
    fn only_punctuation_or_nothing_is_empty() {
        assert_eq!(normalize_for_search(" .-/ "), "");
        assert_eq!(normalize_for_search(""), "");
    }
}
