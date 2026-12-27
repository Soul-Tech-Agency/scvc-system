use super::category_kind::CategoryKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SystemCategory {
    GrainPurchase,
    GrainSale,
    Freight,
    DryingCleaningFee,
    BrokerCommission,
    WithheldTax,
    IntercompanyReceivable,
    IntercompanyPayable,
    /// #148: the two of a contract closed short, created by the first charge that needs one; never
    /// among a company's defaults.
    ContractShortfallReceivable,
    ContractShortfallPayable,
}

text_enum!(SystemCategory, "system_key", "Categoria do sistema inválida.", {
    GrainPurchase => "grain_purchase",
    GrainSale => "grain_sale",
    Freight => "freight",
    DryingCleaningFee => "drying_cleaning_fee",
    BrokerCommission => "broker_commission",
    WithheldTax => "withheld_tax",
    IntercompanyReceivable => "intercompany_receivable",
    IntercompanyPayable => "intercompany_payable",
    ContractShortfallReceivable => "contract_shortfall_receivable",
    ContractShortfallPayable => "contract_shortfall_payable",
});

impl SystemCategory {
    /// ADR 0025 (D4.5): created lazily, in the company that needs one, by the first inter-company
    /// payment; never among a company's defaults. Left out of every revenue and expense figure.
    pub const INTERCOMPANY: [SystemCategory; 2] = [
        SystemCategory::IntercompanyReceivable,
        SystemCategory::IntercompanyPayable,
    ];

    pub fn is_intercompany(&self) -> bool {
        Self::INTERCOMPANY.contains(self)
    }

    pub const EVERY: [SystemCategory; 6] = [
        SystemCategory::GrainPurchase,
        SystemCategory::GrainSale,
        SystemCategory::Freight,
        SystemCategory::DryingCleaningFee,
        SystemCategory::BrokerCommission,
        SystemCategory::WithheldTax,
    ];

    pub fn name(&self) -> &'static str {
        match self {
            SystemCategory::GrainPurchase => "Compra de grão",
            SystemCategory::GrainSale => "Venda de grão",
            SystemCategory::Freight => "Frete",
            SystemCategory::DryingCleaningFee => "Taxa de secagem e limpeza",
            SystemCategory::BrokerCommission => "Comissão de corretagem",
            SystemCategory::WithheldTax => "Impostos retidos",
            SystemCategory::IntercompanyReceivable => "Acerto entre companhias (a receber)",
            SystemCategory::IntercompanyPayable => "Acerto entre companhias (a pagar)",
            SystemCategory::ContractShortfallReceivable => "Diferença de contrato (a receber)",
            SystemCategory::ContractShortfallPayable => "Diferença de contrato (a pagar)",
        }
    }

    pub fn kind(&self) -> CategoryKind {
        match self {
            SystemCategory::GrainPurchase
            | SystemCategory::Freight
            | SystemCategory::BrokerCommission
            | SystemCategory::WithheldTax
            | SystemCategory::IntercompanyPayable
            | SystemCategory::ContractShortfallPayable => CategoryKind::Expense,
            SystemCategory::GrainSale
            | SystemCategory::DryingCleaningFee
            | SystemCategory::IntercompanyReceivable
            | SystemCategory::ContractShortfallReceivable => CategoryKind::Income,
        }
    }
}

pub const SUGGESTED_CATEGORIES: [(&str, CategoryKind); 7] = [
    ("Energia", CategoryKind::Expense),
    ("Salários", CategoryKind::Expense),
    ("Combustível", CategoryKind::Expense),
    ("Manutenção", CategoryKind::Expense),
    ("Impostos", CategoryKind::Expense),
    ("Outras despesas", CategoryKind::Expense),
    ("Outras receitas", CategoryKind::Income),
];

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(SystemCategory);

    #[test]
    fn the_system_categories_have_the_names_and_kinds_of_the_doc() {
        let named: Vec<(&str, CategoryKind)> = SystemCategory::EVERY
            .iter()
            .map(|key| (key.name(), key.kind()))
            .collect();

        assert_eq!(
            named,
            [
                ("Compra de grão", CategoryKind::Expense),
                ("Venda de grão", CategoryKind::Income),
                ("Frete", CategoryKind::Expense),
                ("Taxa de secagem e limpeza", CategoryKind::Income),
                ("Comissão de corretagem", CategoryKind::Expense),
                ("Impostos retidos", CategoryKind::Expense),
            ]
        );
    }

    #[test]
    fn the_intercompany_categories_are_named_by_companhia_and_never_defaults() {
        assert_eq!(
            SystemCategory::INTERCOMPANY.map(|key| (key.as_str(), key.name(), key.kind())),
            [
                (
                    "intercompany_receivable",
                    "Acerto entre companhias (a receber)",
                    CategoryKind::Income
                ),
                (
                    "intercompany_payable",
                    "Acerto entre companhias (a pagar)",
                    CategoryKind::Expense
                ),
            ]
        );
        assert!(
            SystemCategory::EVERY
                .iter()
                .all(|key| !key.is_intercompany())
        );
    }
    #[test]
    fn the_contract_shortfall_categories_count_as_revenue_and_expense_and_are_never_defaults() {
        let keys = [
            SystemCategory::ContractShortfallReceivable,
            SystemCategory::ContractShortfallPayable,
        ];

        assert_eq!(
            keys.map(|key| (key.name(), key.kind())),
            [
                ("Diferença de contrato (a receber)", CategoryKind::Income),
                ("Diferença de contrato (a pagar)", CategoryKind::Expense),
            ]
        );
        assert!(keys.iter().all(|key| !key.is_intercompany()));
        assert!(keys.iter().all(|key| !SystemCategory::EVERY.contains(key)));
    }
}
