use std::fmt;
use std::ops::RangeInclusive;

use shared_kernel::DomainError;
use shared_kernel::value_objects::{Document, DocumentKind};
use zeroize::Zeroizing;

use super::nfe_environment::NfeEnvironment;

const CODE_STATE: &str = "PR";
const CODE_MISSING: &str = "A Receita do Paraná exige o código do responsável técnico (CSRT), e ele ainda não foi configurado neste sistema. Fale com o suporte.";

/// The secret code (CSRT) the state gives the system's supplier. It is never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct SupplierCode(Zeroizing<String>);

impl SupplierCode {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SupplierCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SupplierCode([redacted])")
    }
}

/// What the note's `infRespTec` group is built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupplierGroup {
    pub cnpj: Document,
    pub contact: String,
    pub email: String,
    pub phone: String,
    pub code_id: String,
    pub code: SupplierCode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupplierField {
    Cnpj,
    Contact,
    Email,
    Phone,
    CodeId(NfeEnvironment),
    Code(NfeEnvironment),
}

fn digits(value: &str, length: RangeInclusive<usize>) -> bool {
    length.contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn text(value: &str, length: RangeInclusive<usize>) -> bool {
    length.contains(&value.chars().count())
        && value
            .chars()
            .all(|character| (' '..='ÿ').contains(&character) && !character.is_control())
}

impl SupplierField {
    const ALL: [Self; 8] = [
        Self::Cnpj,
        Self::Contact,
        Self::Email,
        Self::Phone,
        Self::CodeId(NfeEnvironment::Homologation),
        Self::Code(NfeEnvironment::Homologation),
        Self::CodeId(NfeEnvironment::Production),
        Self::Code(NfeEnvironment::Production),
    ];

    /// The sizes are those of NT 2018.005 v1.52, group ZD and section 2.1.
    fn accepts(self, value: &str) -> bool {
        match self {
            Self::Cnpj => {
                Document::new(value).is_ok_and(|document| document.kind() == DocumentKind::Cnpj)
            }
            Self::Contact => text(value, 2..=60),
            Self::Email => text(value, 6..=60) && value.contains('@'),
            Self::Phone => digits(value, 6..=14),
            Self::CodeId(_) => digits(value, 2..=2),
            Self::Code(_) => {
                (16..=36).contains(&value.len())
                    && value.bytes().all(|byte| byte.is_ascii_graphic())
            }
        }
    }
}

/// The company answerable for this system before the states' tax offices, and its codes.
#[derive(Debug, Clone, Default)]
pub struct TechnicalSupplier {
    homologation: Option<SupplierGroup>,
    production: Option<SupplierGroup>,
}

impl TechnicalSupplier {
    /// Reads the settings and names the fields missing or invalid. With nothing filled in,
    /// the supplier is only not configured, and no field is named.
    pub fn read(value: impl Fn(SupplierField) -> Option<String>) -> (Self, Vec<SupplierField>) {
        if SupplierField::ALL
            .iter()
            .all(|field| value(*field).is_none())
        {
            return (Self::default(), Vec::new());
        }
        let accepted = |field: SupplierField| value(field).filter(|value| field.accepts(value));
        let group = |environment| {
            Some(SupplierGroup {
                cnpj: Document::new(&accepted(SupplierField::Cnpj)?).ok()?,
                contact: accepted(SupplierField::Contact)?,
                email: accepted(SupplierField::Email)?,
                phone: accepted(SupplierField::Phone)?,
                code_id: accepted(SupplierField::CodeId(environment))?,
                code: SupplierCode(Zeroizing::new(accepted(SupplierField::Code(environment))?)),
            })
        };
        let supplier = Self {
            homologation: group(NfeEnvironment::Homologation),
            production: group(NfeEnvironment::Production),
        };
        let refused = SupplierField::ALL
            .into_iter()
            .filter(|field| accepted(*field).is_none())
            .collect();
        (supplier, refused)
    }

    /// The group of a note, by its issuer's state: `None` where the state doesn't ask for it.
    pub fn group_for(
        &self,
        issuer_state: &str,
        environment: NfeEnvironment,
    ) -> Result<Option<SupplierGroup>, DomainError> {
        if issuer_state != CODE_STATE {
            return Ok(None);
        }
        let group = match environment {
            NfeEnvironment::Homologation => &self.homologation,
            NfeEnvironment::Production => &self.production,
        };
        match group {
            Some(group) => Ok(Some(group.clone())),
            None => Err(DomainError::Rule {
                code: "nfe_not_buildable",
                message: CODE_MISSING.to_string(),
            }),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const HOMOLOGATION: NfeEnvironment = NfeEnvironment::Homologation;
    const PRODUCTION: NfeEnvironment = NfeEnvironment::Production;

    fn filled(field: SupplierField) -> &'static str {
        match field {
            SupplierField::Cnpj => "11.222.333/0001-81",
            SupplierField::Contact => "Contato Inventado",
            SupplierField::Email => "contato@example.com",
            SupplierField::Phone => "41999999999",
            SupplierField::CodeId(HOMOLOGATION) => "01",
            SupplierField::CodeId(PRODUCTION) => "02",
            SupplierField::Code(HOMOLOGATION) => "CODIGO-INVENTADO-DE-TESTE",
            SupplierField::Code(PRODUCTION) => "OUTRO-CODIGO-INVENTADO",
        }
    }

    pub fn configured() -> TechnicalSupplier {
        TechnicalSupplier::read(|field| Some(filled(field).to_string())).0
    }

    pub fn with(
        changed: SupplierField,
        value: Option<&str>,
    ) -> (TechnicalSupplier, Vec<SupplierField>) {
        TechnicalSupplier::read(|field| {
            if field == changed {
                value.map(str::to_string)
            } else {
                Some(filled(field).to_string())
            }
        })
    }

    fn works(supplier: &TechnicalSupplier, environment: NfeEnvironment) -> bool {
        supplier.group_for("PR", environment).is_ok()
    }

    #[test]
    fn a_complete_configuration_gives_each_environment_its_own_code() {
        let (supplier, refused) = TechnicalSupplier::read(|field| Some(filled(field).to_string()));

        assert!(refused.is_empty());
        for environment in [HOMOLOGATION, PRODUCTION] {
            let group = supplier.group_for("PR", environment).unwrap().unwrap();
            assert_eq!(group.cnpj.as_str(), "11222333000181");
            assert_eq!(group.code_id, filled(SupplierField::CodeId(environment)));
            assert_eq!(
                group.code.expose(),
                filled(SupplierField::Code(environment))
            );
        }
    }

    #[test]
    fn nothing_filled_in_refuses_only_the_notes_of_parana_and_names_no_field() {
        let (supplier, refused) = TechnicalSupplier::read(|_| None);

        assert!(refused.is_empty());
        for environment in [HOMOLOGATION, PRODUCTION] {
            match supplier.group_for("PR", environment) {
                Err(DomainError::Rule { code, message }) => {
                    assert_eq!(code, "nfe_not_buildable");
                    assert_eq!(message, CODE_MISSING);
                }
                other => panic!("expected a refusal, got {other:?}"),
            }
            assert_eq!(supplier.group_for("SP", environment).unwrap(), None);
        }
    }

    #[test]
    fn a_state_other_than_parana_never_gets_the_group() {
        for state in ["SP", "SC", "MS"] {
            assert_eq!(configured().group_for(state, PRODUCTION).unwrap(), None);
        }
    }

    #[test]
    fn a_missing_id_or_code_refuses_only_its_environment() {
        for missing in [
            SupplierField::CodeId(HOMOLOGATION),
            SupplierField::Code(HOMOLOGATION),
        ] {
            let (supplier, refused) = with(missing, None);

            assert_eq!(refused, [missing]);
            assert!(!works(&supplier, HOMOLOGATION));
            assert!(works(&supplier, PRODUCTION));
        }
    }

    #[test]
    fn an_environment_left_empty_refuses_only_its_notes() {
        let (supplier, refused) = TechnicalSupplier::read(|field| match field {
            SupplierField::CodeId(PRODUCTION) | SupplierField::Code(PRODUCTION) => None,
            other => Some(filled(other).to_string()),
        });

        assert_eq!(
            refused,
            [
                SupplierField::CodeId(PRODUCTION),
                SupplierField::Code(PRODUCTION)
            ]
        );
        assert!(works(&supplier, HOMOLOGATION));
        assert!(!works(&supplier, PRODUCTION));
    }

    #[test]
    fn a_code_has_from_16_to_36_characters() {
        let field = SupplierField::Code(PRODUCTION);
        for (length, accepted) in [(15, false), (16, true), (36, true), (37, false)] {
            let (supplier, refused) = with(field, Some(&"X".repeat(length)));

            assert_eq!(works(&supplier, PRODUCTION), accepted, "{length}");
            assert_eq!(refused.is_empty(), accepted, "{length}");
        }
        assert_eq!(with(field, Some("CODIGO COM ESPACO NO MEIO")).1, [field]);
    }

    #[test]
    fn an_invalid_shared_field_refuses_both_environments() {
        for (field, value) in [
            (SupplierField::Cnpj, "11222333000182"),
            (SupplierField::Cnpj, "52998224725"),
            (SupplierField::Contact, "A"),
            (SupplierField::Email, "sem-arroba.example.com"),
            (SupplierField::Phone, "(41) 99999-9999"),
        ] {
            let (supplier, refused) = with(field, Some(value));

            assert_eq!(refused, [field], "{value}");
            assert!(!works(&supplier, HOMOLOGATION), "{value}");
            assert!(!works(&supplier, PRODUCTION), "{value}");
        }
    }

    #[test]
    fn an_id_has_two_digits() {
        let field = SupplierField::CodeId(PRODUCTION);
        for value in ["1", "001", "A1"] {
            assert_eq!(with(field, Some(value)).1, [field], "{value}");
        }
    }

    #[test]
    fn never_prints_a_code() {
        let printed = format!("{:?}", configured());

        assert!(printed.contains("[redacted]"));
        for environment in [HOMOLOGATION, PRODUCTION] {
            assert!(!printed.contains(filled(SupplierField::Code(environment))));
        }
    }
}
