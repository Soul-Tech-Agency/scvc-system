use std::str::FromStr;

use shared_kernel::DomainError;
use shared_kernel::value_objects::{Document, DocumentKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PersonKind {
    Individual,
    Company,
}

impl PersonKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Individual => "individual",
            Self::Company => "company",
        }
    }

    pub fn of(document: &Document) -> Self {
        match document.kind() {
            DocumentKind::Cpf => Self::Individual,
            DocumentKind::Cnpj => Self::Company,
        }
    }

    pub fn effective(
        document: Option<&Document>,
        requested: Option<PersonKind>,
    ) -> Result<Self, DomainError> {
        match (document, requested) {
            (Some(document), Some(requested)) if Self::of(document) != requested => {
                Err(DomainError::Invalid {
                    field: "document",
                    message: "O CPF/CNPJ não corresponde ao tipo de pessoa.".to_string(),
                })
            }
            (Some(document), _) => Ok(Self::of(document)),
            (None, Some(requested)) => Ok(requested),
            (None, None) => Err(DomainError::Invalid {
                field: "person_kind",
                message: "Informe se é pessoa física ou jurídica.".to_string(),
            }),
        }
    }
}

impl FromStr for PersonKind {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "individual" => Ok(Self::Individual),
            "company" => Ok(Self::Company),
            _ => Err(DomainError::Invalid {
                field: "person_kind",
                message: "Tipo de pessoa inválido.".to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cpf() -> Document {
        Document::new("52998224725").unwrap()
    }

    fn cnpj() -> Document {
        Document::new("11222333000181").unwrap()
    }

    #[test]
    fn a_cpf_is_an_individual_and_a_cnpj_a_company() {
        assert_eq!(PersonKind::of(&cpf()), PersonKind::Individual);
        assert_eq!(PersonKind::of(&cnpj()), PersonKind::Company);
    }

    #[test]
    fn the_document_gives_the_kind_and_must_agree_with_a_requested_one() {
        assert_eq!(
            PersonKind::effective(Some(&cpf()), None).unwrap(),
            PersonKind::Individual
        );
        assert_eq!(
            PersonKind::effective(Some(&cnpj()), Some(PersonKind::Company)).unwrap(),
            PersonKind::Company
        );
        match PersonKind::effective(Some(&cpf()), Some(PersonKind::Company)) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "document");
                assert_eq!(message, "O CPF/CNPJ não corresponde ao tipo de pessoa.");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn without_a_document_the_kind_is_required() {
        assert_eq!(
            PersonKind::effective(None, Some(PersonKind::Company)).unwrap(),
            PersonKind::Company
        );
        match PersonKind::effective(None, None) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "person_kind");
                assert_eq!(message, "Informe se é pessoa física ou jurídica.");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn parses_only_the_two_stored_values() {
        for kind in [PersonKind::Individual, PersonKind::Company] {
            assert_eq!(kind.as_str().parse::<PersonKind>().unwrap(), kind);
        }
        for value in ["", "other", "Individual"] {
            assert!(matches!(
                value.parse::<PersonKind>(),
                Err(DomainError::Invalid {
                    field: "person_kind",
                    ..
                })
            ));
        }
    }
}
