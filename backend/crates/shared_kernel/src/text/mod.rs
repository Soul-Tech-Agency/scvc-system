use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

pub mod business_name;

pub fn is_hidden(character: char) -> bool {
    character.is_control()
        || matches!(
            character.general_category(),
            GeneralCategory::Format
                | GeneralCategory::LineSeparator
                | GeneralCategory::ParagraphSeparator
        )
}

pub fn without_hidden(input: &str) -> String {
    input
        .chars()
        .filter(|character| !is_hidden(*character))
        .nfc()
        .collect()
}

pub fn normalize_for_search(input: &str) -> String {
    let cleaned: String = input
        .nfd()
        .flat_map(char::to_lowercase)
        .filter(|character| !is_combining_mark(*character))
        .filter(|character| character.is_alphanumeric() || character.is_whitespace())
        .collect();

    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A harvest inside a sentence: "safra Soja 2025/26", or the name alone when it already starts
/// with the word ("Safra 25/26").
pub fn harvest_text(name: &str) -> String {
    let first = name
        .split(|character: char| !character.is_alphanumeric())
        .next();
    if first.is_some_and(|word| word.eq_ignore_ascii_case("safra")) {
        name.to_string()
    } else {
        format!("safra {name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_hidden_removes_control_format_and_separator_characters() {
        assert_eq!(
            without_hidden("PIX\u{0007} JO\u{200B}AO\u{2028}\u{2029}\u{FEFF}\u{202E}"),
            "PIX JOAO"
        );
    }

    #[test]
    fn without_hidden_removes_a_hidden_character_before_composing() {
        assert_eq!(without_hidden("A\u{200B}\u{0303}"), "\u{00C3}");
    }

    #[test]
    fn without_hidden_composes_to_nfc_and_does_not_trim() {
        assert_eq!(without_hidden("  Joa\u{0303}o  "), "  João  ");
    }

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
    fn a_harvest_named_safra_is_not_called_safra_twice() {
        for (name, text) in [
            ("Soja 2025/26", "safra Soja 2025/26"),
            ("Safra 25/26", "Safra 25/26"),
            ("SAFRA-2026", "SAFRA-2026"),
            ("Safrinha 2026", "safra Safrinha 2026"),
        ] {
            assert_eq!(harvest_text(name), text);
        }
    }

    #[test]
    fn only_punctuation_or_nothing_is_empty() {
        assert_eq!(normalize_for_search(" .-/ "), "");
        assert_eq!(normalize_for_search(""), "");
    }
}
