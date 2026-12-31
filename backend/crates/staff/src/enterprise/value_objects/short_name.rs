const FIRST_NAME_MAX: usize = 30;
const PARTICLES: [&str; 6] = ["da", "de", "do", "das", "dos", "e"];

/// Enough of an account's name to recognise the person: the first name and the initials of the
/// surnames, "José S. P.".
pub fn short_name(name: &str) -> String {
    let mut words = name.split_whitespace();
    let first: String = words
        .next()
        .unwrap_or_default()
        .chars()
        .take(FIRST_NAME_MAX)
        .collect();
    let initials = words
        .filter(|word| !PARTICLES.contains(&word.to_lowercase().as_str()))
        .filter_map(|word| word.chars().find(|character| character.is_alphanumeric()))
        .map(|initial| format!("{}.", initial.to_uppercase()));
    std::iter::once(first)
        .chain(initials)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_first_name_and_the_initials_of_the_surnames() {
        for (name, short) in [
            ("José da Silva Pereira", "José S. P."),
            ("  maria   DOS  santos e  souza ", "maria S. S."),
            ("Cícero", "Cícero"),
            ("Ana élida", "Ana É."),
            ("Cerealista Exemplo Ltda - ME", "Cerealista E. L. M."),
            ("12.345.678 João Souza", "12.345.678 J. S."),
            ("", ""),
        ] {
            assert_eq!(short_name(name), short);
        }
    }

    #[test]
    fn cuts_a_long_first_word() {
        let name = format!("{} Silva", "É".repeat(80));

        assert_eq!(short_name(&name), format!("{} S.", "É".repeat(30)));
    }
}
