use super::document_definition::{FreeFieldTypeKey, PartnerRole};
use super::variable_key::{VariableGroup, VariableKey};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogVariable {
    pub key: VariableKey,
    pub label: &'static str,
    pub sample: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogGroup {
    pub group: VariableGroup,
    pub label: Option<&'static str>,
    pub variables: &'static [CatalogVariable],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentCatalog {
    pub groups: &'static [CatalogGroup],
    pub partner_roles: &'static [PartnerRole],
    pub free_field_types: &'static [FreeFieldTypeKey],
}

const fn variable(
    key: VariableKey,
    label: &'static str,
    sample: Option<&'static str>,
) -> CatalogVariable {
    CatalogVariable { key, label, sample }
}

const ADDRESS_SAMPLE: &str = "Rua das Palmeiras, 100, Sala 2, Centro, Rio Verde/GO, CEP 75901-000";

const COMPANY: &[CatalogVariable] = &[
    variable(VariableKey::CompanyName, "Nome", None),
    variable(
        VariableKey::CompanyDocument,
        "CPF/CNPJ",
        Some("12.345.678/0001-90"),
    ),
    variable(VariableKey::CompanyLegalName, "Razão social", None),
    variable(VariableKey::CompanyTradeName, "Nome fantasia", None),
    variable(
        VariableKey::CompanyStateRegistration,
        "Inscrição estadual",
        Some("123456789"),
    ),
    variable(
        VariableKey::CompanyAddress,
        "Endereço completo",
        Some(ADDRESS_SAMPLE),
    ),
    variable(VariableKey::CompanyCity, "Cidade", Some("Rio Verde")),
    variable(VariableKey::CompanyState, "UF", Some("GO")),
    variable(VariableKey::CompanyZip, "CEP", Some("75901-000")),
];

const PARTNER: &[CatalogVariable] = &[
    variable(VariableKey::PartnerName, "Nome", None),
    variable(
        VariableKey::PartnerDocument,
        "CPF/CNPJ",
        Some("529.982.247-25"),
    ),
    variable(
        VariableKey::PartnerStateRegistration,
        "Inscrição estadual",
        Some("123456789"),
    ),
    variable(
        VariableKey::PartnerAddress,
        "Endereço completo",
        Some(ADDRESS_SAMPLE),
    ),
    variable(VariableKey::PartnerCity, "Cidade", Some("Rio Verde")),
    variable(VariableKey::PartnerState, "UF", Some("GO")),
    variable(VariableKey::PartnerZip, "CEP", Some("75901-000")),
    variable(
        VariableKey::PartnerPhone,
        "Telefone",
        Some("(64) 99999-1234"),
    ),
];

const CONTRACT: &[CatalogVariable] = &[
    variable(VariableKey::ContractNumber, "Número", Some("004/2026")),
    variable(
        VariableKey::ContractDate,
        "Data do contrato",
        Some("05/12/2026"),
    ),
    variable(VariableKey::ContractProduct, "Produto", Some("Soja")),
    variable(VariableKey::ContractHarvest, "Safra", Some("2026/27")),
    variable(
        VariableKey::ContractQuantitySacks,
        "Quantidade (sacas)",
        Some("1.000,00 sc"),
    ),
    variable(
        VariableKey::ContractQuantityKg,
        "Quantidade (kg)",
        Some("60.000 kg"),
    ),
    variable(
        VariableKey::ContractPricing,
        "Forma de preço",
        Some("Preço fixo"),
    ),
    variable(
        VariableKey::ContractPricePerSack,
        "Preço por saca",
        Some("R$ 120,00"),
    ),
    variable(
        VariableKey::ContractPricePerSackWords,
        "Preço por saca por extenso",
        Some("cento e vinte reais"),
    ),
    variable(
        VariableKey::ContractTotal,
        "Valor total",
        Some("R$ 120.000,00"),
    ),
    variable(
        VariableKey::ContractTotalWords,
        "Valor total por extenso",
        Some("cento e vinte mil reais"),
    ),
    variable(
        VariableKey::ContractPremiumPerSack,
        "Adicional por saca",
        Some("R$ 2,00 por saca"),
    ),
    variable(
        VariableKey::ContractPaymentModality,
        "Modalidade de pagamento",
        Some("A prazo"),
    ),
    variable(
        VariableKey::ContractPaymentCondition,
        "Condição de pagamento",
        Some("A prazo, 30 dias após cada entrega"),
    ),
    variable(
        VariableKey::ContractPaymentTermDays,
        "Prazo (dias)",
        Some("30"),
    ),
    variable(
        VariableKey::ContractPaymentDueOn,
        "Data de vencimento",
        Some("15/03/2027"),
    ),
    variable(
        VariableKey::ContractDeliveryFrom,
        "Início da entrega",
        Some("01/02/2027"),
    ),
    variable(
        VariableKey::ContractDeliveryUntil,
        "Fim da entrega",
        Some("31/03/2027"),
    ),
    variable(
        VariableKey::ContractDeliveryPeriod,
        "Período de entrega",
        Some("de 01/02/2027 a 31/03/2027"),
    ),
    variable(VariableKey::ContractNotes, "Observações", None),
    variable(VariableKey::ContractBroker, "Corretor", None),
    variable(
        VariableKey::ContractBrokerCommission,
        "Comissão do corretor",
        Some("R$ 0,10 por saca"),
    ),
];

const DATE: &[CatalogVariable] = &[
    variable(VariableKey::DateToday, "Hoje", Some("21/12/2026")),
    variable(
        VariableKey::DateTodayWords,
        "Hoje por extenso",
        Some("21 de dezembro de 2026"),
    ),
];

const DOCUMENT: &[CatalogVariable] = &[variable(
    VariableKey::DocumentNumber,
    "Número do documento",
    Some("Nº 0001"),
)];

impl DocumentCatalog {
    pub const CURRENT: DocumentCatalog = DocumentCatalog {
        groups: &[
            CatalogGroup {
                group: VariableGroup::Company,
                label: Some("Empresa"),
                variables: COMPANY,
            },
            CatalogGroup {
                group: VariableGroup::Partner,
                label: None,
                variables: PARTNER,
            },
            CatalogGroup {
                group: VariableGroup::Contract,
                label: Some("Contrato"),
                variables: CONTRACT,
            },
            CatalogGroup {
                group: VariableGroup::Date,
                label: Some("Data"),
                variables: DATE,
            },
            CatalogGroup {
                group: VariableGroup::Document,
                label: Some("Documento"),
                variables: DOCUMENT,
            },
        ],
        partner_roles: &PartnerRole::ALL,
        free_field_types: &FreeFieldTypeKey::ALL,
    };

    pub fn variable(&self, key: VariableKey) -> Option<&'static CatalogVariable> {
        self.groups
            .iter()
            .flat_map(|group| group.variables.iter())
            .find(|variable| variable.key == key)
    }

    pub fn group_label(&self, key: VariableKey, role: Option<PartnerRole>) -> &'static str {
        match key.group() {
            VariableGroup::Partner => role.unwrap_or(PartnerRole::Partner).label(),
            group => self
                .groups
                .iter()
                .find(|candidate| candidate.group == group)
                .and_then(|candidate| candidate.label)
                .unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::document_definition::DataSource;

    #[test]
    fn lists_every_key_once_in_the_order_of_the_keys() {
        let keys: Vec<VariableKey> = DocumentCatalog::CURRENT
            .groups
            .iter()
            .flat_map(|group| group.variables.iter().map(|variable| variable.key))
            .collect();
        assert_eq!(keys, VariableKey::ALL);
    }

    #[test]
    fn each_variable_sits_in_its_own_group() {
        for group in DocumentCatalog::CURRENT.groups {
            for variable in group.variables {
                assert_eq!(variable.key.group(), group.group);
            }
        }
    }

    #[test]
    fn the_partner_group_has_no_label_of_its_own() {
        let labels: Vec<Option<&str>> = DocumentCatalog::CURRENT
            .groups
            .iter()
            .map(|group| group.label)
            .collect();
        assert_eq!(
            labels,
            [
                Some("Empresa"),
                None,
                Some("Contrato"),
                Some("Data"),
                Some("Documento")
            ]
        );
    }

    #[test]
    fn the_partner_group_takes_the_role_label() {
        let catalog = DocumentCatalog::CURRENT;
        assert_eq!(
            catalog.group_label(VariableKey::PartnerDocument, Some(PartnerRole::Seller)),
            "Vendedor"
        );
        assert_eq!(
            catalog.group_label(VariableKey::ContractNumber, Some(PartnerRole::Seller)),
            "Contrato"
        );
    }

    #[test]
    fn carries_the_picker_labels_and_the_ac_60_samples() {
        let catalog = DocumentCatalog::CURRENT;
        assert_eq!(
            catalog.variable(VariableKey::PartnerDocument),
            Some(&CatalogVariable {
                key: VariableKey::PartnerDocument,
                label: "CPF/CNPJ",
                sample: Some("529.982.247-25"),
            })
        );
        assert_eq!(
            catalog
                .variable(VariableKey::ContractTotalWords)
                .and_then(|variable| variable.sample),
            Some("cento e vinte mil reais")
        );
    }

    #[test]
    fn offers_the_four_roles_and_the_five_free_field_types() {
        let catalog = DocumentCatalog::CURRENT;
        let roles: Vec<&str> = catalog
            .partner_roles
            .iter()
            .map(|role| role.label())
            .collect();
        assert_eq!(roles, ["Vendedor", "Comprador", "Produtor", "Parceiro"]);
        let types: Vec<&str> = catalog
            .free_field_types
            .iter()
            .map(|kind| kind.label())
            .collect();
        assert_eq!(
            types,
            [
                "Texto curto",
                "Texto longo",
                "Número",
                "Valor em R$",
                "Data"
            ]
        );
    }

    #[test]
    fn the_premium_is_listed_for_purchase_contracts_only() {
        let premium = DocumentCatalog::CURRENT
            .variable(VariableKey::ContractPremiumPerSack)
            .map(|variable| variable.key.sources());
        assert_eq!(premium, Some(vec![DataSource::PurchaseContract]));
    }
}
