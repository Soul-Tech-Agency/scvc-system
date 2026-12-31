/// The rows a company may have for its file to be built, as the sources count them.
pub const MAX_ROWS: i64 = 500_000;

/// Why the file of a company is not built, nor tried again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    TooLarge,
    Interrupted,
}

impl Refusal {
    pub const ALL: [Refusal; 2] = [Refusal::TooLarge, Refusal::Interrupted];

    /// What `last_error` keeps. It names the ceiling, so a release with another one takes the
    /// refused exports up again by itself.
    pub fn key(self) -> String {
        let reason = match self {
            Refusal::TooLarge => "too_large",
            Refusal::Interrupted => "interrupted",
        };
        format!("refused_at_{MAX_ROWS}/{reason}")
    }

    pub fn of(last_error: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|refusal| refusal.key() == last_error)
    }

    pub fn message(self) -> &'static str {
        match self {
            Refusal::TooLarge => {
                "Esta companhia tem dados demais para um arquivo só, por isso ele não foi montado. Nada foi apagado. Fale com o suporte."
            }
            Refusal::Interrupted => {
                "Tentamos montar o arquivo várias vezes e não conseguimos. Nada foi apagado. Fale com o suporte."
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_is_read_back_from_its_key_which_names_the_ceiling() {
        assert_eq!(Refusal::TooLarge.key(), "refused_at_500000/too_large");
        for refusal in Refusal::ALL {
            assert_eq!(Refusal::of(&refusal.key()), Some(refusal));
        }
    }

    #[test]
    fn a_failure_and_the_refusal_of_another_ceiling_are_not_refusals() {
        for error in [
            "source:fiscal/unexpected",
            "build/interrupted:5",
            "refused_at_1/too_large",
        ] {
            assert_eq!(Refusal::of(error), None, "{error}");
        }
    }

    #[test]
    fn each_message_says_that_nothing_was_deleted_and_what_to_do() {
        for refusal in Refusal::ALL {
            assert!(
                refusal
                    .message()
                    .ends_with(" Nada foi apagado. Fale com o suporte."),
                "{refusal:?}"
            );
        }
    }
}
