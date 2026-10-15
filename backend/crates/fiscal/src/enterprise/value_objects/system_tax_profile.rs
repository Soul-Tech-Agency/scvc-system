use shared_kernel::value_objects::DocumentKind;

use crate::enterprise::value_objects::state_registration::StateRegistration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SystemTaxProfile {
    RuralProducer,
    Taxpayer,
    NonTaxpayer,
}

text_enum!(SystemTaxProfile, "system_key", "Perfil do sistema inválido.", {
    RuralProducer => "rural_producer",
    Taxpayer => "taxpayer",
    NonTaxpayer => "non_taxpayer",
});

impl SystemTaxProfile {
    pub fn default_name(&self) -> &'static str {
        match self {
            SystemTaxProfile::RuralProducer => "Produtor rural",
            SystemTaxProfile::Taxpayer => "Empresa contribuinte do ICMS",
            SystemTaxProfile::NonTaxpayer => "Não contribuinte",
        }
    }

    pub fn derive(document: DocumentKind, registration: Option<&StateRegistration>) -> Self {
        match (registration, document) {
            (Some(StateRegistration::Numeric(_)), DocumentKind::Cpf) => {
                SystemTaxProfile::RuralProducer
            }
            (Some(StateRegistration::Numeric(_)), DocumentKind::Cnpj) => SystemTaxProfile::Taxpayer,
            (Some(StateRegistration::Exempt) | None, _) => SystemTaxProfile::NonTaxpayer,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numeric() -> StateRegistration {
        StateRegistration::Numeric("9012345678".to_string())
    }

    #[test]
    fn a_cpf_with_a_numeric_registration_is_a_rural_producer() {
        assert_eq!(
            SystemTaxProfile::derive(DocumentKind::Cpf, Some(&numeric())),
            SystemTaxProfile::RuralProducer
        );
    }

    #[test]
    fn a_cnpj_with_a_numeric_registration_is_a_taxpayer() {
        assert_eq!(
            SystemTaxProfile::derive(DocumentKind::Cnpj, Some(&numeric())),
            SystemTaxProfile::Taxpayer
        );
    }

    #[test]
    fn isento_or_no_registration_is_a_non_taxpayer_whatever_the_document() {
        for document in [DocumentKind::Cpf, DocumentKind::Cnpj] {
            assert_eq!(
                SystemTaxProfile::derive(document, Some(&StateRegistration::Exempt)),
                SystemTaxProfile::NonTaxpayer
            );
            assert_eq!(
                SystemTaxProfile::derive(document, None),
                SystemTaxProfile::NonTaxpayer
            );
        }
    }

    #[test]
    fn the_three_profiles_have_the_names_the_company_starts_with() {
        assert_eq!(
            SystemTaxProfile::ALL
                .iter()
                .map(SystemTaxProfile::default_name)
                .collect::<Vec<_>>(),
            [
                "Produtor rural",
                "Empresa contribuinte do ICMS",
                "Não contribuinte"
            ]
        );
    }
}
