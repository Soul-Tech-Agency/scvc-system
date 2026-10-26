use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

pub fn collation_key(text: &str) -> String {
    text.nfd()
        .filter(|character| !is_combining_mark(*character))
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_accents_and_case() {
        assert_eq!(collation_key("Álvaro"), "alvaro");
        assert_eq!(collation_key("ÍSIS Conceição"), "isis conceicao");
    }

    #[test]
    fn orders_names_as_the_pt_br_alphabet() {
        let mut names = vec!["Zélia", "Bruno", "ana", "Álvaro", "Ísis"];
        names.sort_by_key(|name| collation_key(name));

        assert_eq!(names, ["Álvaro", "ana", "Bruno", "Ísis", "Zélia"]);
    }
}
