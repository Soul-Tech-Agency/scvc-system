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
    normalize_name(value).replace(' ', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowercases_removes_accents_and_punctuation() {
        assert_eq!(normalize_name("  Óleo  Diesel-S10 "), "oleo diesel s10");
    }

    #[test]
    fn name_key_also_ignores_spaces() {
        assert_eq!(name_key("Diesel S-10"), name_key("Diesel S10"));
        assert_eq!(name_key("Milho Verde"), name_key("MilhoVerde"));
    }
}
