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
        VariableKey::ContractQuantityOrValue,
        "Quantidade ou valor",
        Some("1.000,00 sc"),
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
    fn the_premium_is_listed_for_both_kinds_of_contract() {
        let premium = DocumentCatalog::CURRENT
            .variable(VariableKey::ContractPremiumPerSack)
            .map(|variable| variable.key.sources());
        assert_eq!(
            premium,
            Some(vec![DataSource::PurchaseContract, DataSource::SaleContract])
        );
    }

    #[test]
    fn every_picker_label_is_the_one_of_the_adr_table() {
        let catalog = DocumentCatalog::CURRENT;
        let expected = [
            ("company.name", "Nome"),
            ("company.document", "CPF/CNPJ"),
            ("company.legal_name", "Razão social"),
            ("company.trade_name", "Nome fantasia"),
            ("company.state_registration", "Inscrição estadual"),
            ("company.address", "Endereço completo"),
            ("company.city", "Cidade"),
            ("company.state", "UF"),
            ("company.zip", "CEP"),
            ("partner.name", "Nome"),
            ("partner.document", "CPF/CNPJ"),
            ("partner.state_registration", "Inscrição estadual"),
            ("partner.address", "Endereço completo"),
            ("partner.city", "Cidade"),
            ("partner.state", "UF"),
            ("partner.zip", "CEP"),
            ("partner.phone", "Telefone"),
            ("contract.number", "Número"),
            ("contract.date", "Data do contrato"),
            ("contract.product", "Produto"),
            ("contract.harvest", "Safra"),
            ("contract.quantity_sacks", "Quantidade (sacas)"),
            ("contract.quantity_kg", "Quantidade (kg)"),
            ("contract.quantity_or_value", "Quantidade ou valor"),
            ("contract.pricing", "Forma de preço"),
            ("contract.price_per_sack", "Preço por saca"),
            (
                "contract.price_per_sack_words",
                "Preço por saca por extenso",
            ),
            ("contract.total", "Valor total"),
            ("contract.total_words", "Valor total por extenso"),
            ("contract.payment_modality", "Modalidade de pagamento"),
            ("contract.payment_condition", "Condição de pagamento"),
            ("contract.payment_term_days", "Prazo (dias)"),
            ("contract.payment_due_on", "Data de vencimento"),
            ("contract.delivery_from", "Início da entrega"),
            ("contract.delivery_until", "Fim da entrega"),
            ("contract.delivery_period", "Período de entrega"),
            ("contract.notes", "Observações"),
            ("contract.broker", "Corretor"),
            ("contract.broker_commission", "Comissão do corretor"),
            ("contract.premium_per_sack", "Adicional por saca"),
            ("date.today", "Hoje"),
            ("date.today_words", "Hoje por extenso"),
            ("document.number", "Número do documento"),
        ];
        assert_eq!(expected.len(), VariableKey::ALL.len());
        for (key, label) in expected {
            let key = VariableKey::parse(key).unwrap();
            assert_eq!(
                catalog.variable(key).map(|variable| variable.label),
                Some(label)
            );
        }
    }

    #[test]
    fn the_samples_of_ac_60_are_the_printed_formats() {
        let catalog = DocumentCatalog::CURRENT;
        for (key, sample) in [
            ("company.document", "12.345.678/0001-90"),
            ("partner.document", "529.982.247-25"),
            ("partner.phone", "(64) 99999-1234"),
            ("contract.number", "004/2026"),
            ("contract.date", "05/12/2026"),
            ("contract.quantity_sacks", "1.000,00 sc"),
            ("contract.quantity_kg", "60.000 kg"),
            ("contract.quantity_or_value", "1.000,00 sc"),
            ("contract.price_per_sack", "R$ 120,00"),
            ("contract.price_per_sack_words", "cento e vinte reais"),
            ("contract.total", "R$ 120.000,00"),
            ("contract.premium_per_sack", "R$ 2,00 por saca"),
            (
                "contract.payment_condition",
                "A prazo, 30 dias após cada entrega",
            ),
            ("contract.payment_due_on", "15/03/2027"),
            ("contract.delivery_period", "de 01/02/2027 a 31/03/2027"),
            ("contract.broker_commission", "R$ 0,10 por saca"),
            ("date.today", "21/12/2026"),
            ("date.today_words", "21 de dezembro de 2026"),
            ("document.number", "Nº 0001"),
        ] {
            let key = VariableKey::parse(key).unwrap();
            assert_eq!(
                catalog.variable(key).and_then(|variable| variable.sample),
                Some(sample)
            );
        }
    }

    #[test]
    fn the_group_label_of_a_partner_chip_defaults_to_parceiro_without_a_role() {
        let catalog = DocumentCatalog::CURRENT;
        assert_eq!(
            catalog.group_label(VariableKey::PartnerName, None),
            "Parceiro"
        );
        for (role, label) in [
            (PartnerRole::Seller, "Vendedor"),
            (PartnerRole::Buyer, "Comprador"),
            (PartnerRole::Producer, "Produtor"),
            (PartnerRole::Partner, "Parceiro"),
        ] {
            assert_eq!(
                catalog.group_label(VariableKey::PartnerPhone, Some(role)),
                label
            );
        }
        assert_eq!(
            catalog.group_label(VariableKey::CompanyName, None),
            "Empresa"
        );
        assert_eq!(catalog.group_label(VariableKey::DateToday, None), "Data");
        assert_eq!(
            catalog.group_label(VariableKey::DocumentNumber, None),
            "Documento"
        );
    }
}
