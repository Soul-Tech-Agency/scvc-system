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

pub(crate) fn name_key(value: &str) -> String {
    let cleaned: String = value
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_key_ignores_case_accents_and_spaces_but_keeps_punctuation() {
        assert_eq!(name_key("  Óleo  Diesel-S10 "), "oleo diesel-s10");
        assert_eq!(name_key("MILHO"), name_key("milho"));
        assert_ne!(name_key("Diesel S-10"), name_key("Diesel S10"));
    }

    #[test]
    fn lowercases_removes_accents_and_punctuation() {
        assert_eq!(normalize_name("  Óleo  Diesel-S10 "), "oleo diesel s10");
    }
}
