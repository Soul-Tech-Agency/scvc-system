use shared_kernel::DomainError;
use shared_kernel::text::{is_hidden, without_hidden};

const MAX_CHARACTERS: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardTitle(String);

impl CardTitle {
    pub fn new(text: &str, field: &'static str) -> Result<Self, DomainError> {
        let invalid = |message: &str| DomainError::Invalid {
            field,
            message: message.to_string(),
        };
        let title = text.trim();
        if title.is_empty() {
            return Err(invalid("Informe o título do card."));
        }
        if title.chars().any(is_hidden) {
            return Err(invalid("O título do card tem caracteres inválidos."));
        }
        if title.chars().count() > MAX_CHARACTERS {
            return Err(invalid("O título do card tem no máximo 60 caracteres."));
        }
        Ok(Self(title.to_string()))
    }

    pub fn suggested(text: &str) -> Self {
        let clean = without_hidden(text);
        let title = clean.trim();
        if title.chars().count() <= MAX_CHARACTERS {
            return Self(title.to_string());
        }
        let start: String = title.chars().take(MAX_CHARACTERS - 1).collect();
        Self(format!("{start}…"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_and_accepts_1_to_60_characters() {
        assert_eq!(CardTitle::new("  Caixa ", "f").unwrap().as_str(), "Caixa");
        assert!(CardTitle::new(&"ã".repeat(60), "f").is_ok());
    }

    #[test]
    fn refuses_an_empty_a_long_and_a_title_with_control_or_bidi_characters() {
        for text in ["", "   ", &"a".repeat(61), "Cai\nxa", "Cai\u{202E}xa"] {
            assert!(
                matches!(
                    CardTitle::new(text, "cards/0/title"),
                    Err(DomainError::Invalid {
                        field: "cards/0/title",
                        ..
                    })
                ),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_long_suggested_title_is_cut_at_60_with_an_ellipsis() {
        let title = CardTitle::suggested(&format!("Estoque · {}", "á".repeat(80)));

        assert_eq!(title.as_str().chars().count(), 60);
        assert!(title.as_str().ends_with('…'));
        assert!(CardTitle::new(title.as_str(), "f").is_ok());
    }
}
