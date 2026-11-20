use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

pub(crate) fn normalize_name(value: &str) -> String {
    let cleaned: String = value
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn normalize_document_prefix(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowercases_and_removes_accents() {
        assert_eq!(normalize_name("JOÃO Conceição"), "joao conceicao");
    }

    #[test]
    fn removes_punctuation_and_collapses_spaces() {
        assert_eq!(
            normalize_name("  Silva & Filhos,  Ltda.  "),
            "silva filhos ltda"
        );
    }

    #[test]
    fn keeps_digits() {
        assert_eq!(normalize_name("Fazenda 3 Irmãos"), "fazenda 3 irmaos");
    }

    #[test]
    fn document_prefix_drops_punctuation_and_uppercases() {
        assert_eq!(normalize_document_prefix("12.abc.345/"), "12ABC345");
    }
}
