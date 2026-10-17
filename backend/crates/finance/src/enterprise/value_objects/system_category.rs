use super::category_kind::CategoryKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SystemCategory {
    GrainPurchase,
    GrainSale,
    Freight,
    DryingCleaningFee,
    BrokerCommission,
    WithheldTax,
}

text_enum!(SystemCategory, "system_key", "Categoria do sistema inválida.", {
    GrainPurchase => "grain_purchase",
    GrainSale => "grain_sale",
    Freight => "freight",
    DryingCleaningFee => "drying_cleaning_fee",
    BrokerCommission => "broker_commission",
    WithheldTax => "withheld_tax",
});

impl SystemCategory {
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
        }
    }

    pub fn kind(&self) -> CategoryKind {
        match self {
            SystemCategory::GrainPurchase
            | SystemCategory::Freight
            | SystemCategory::BrokerCommission
            | SystemCategory::WithheldTax => CategoryKind::Expense,
            SystemCategory::GrainSale | SystemCategory::DryingCleaningFee => CategoryKind::Income,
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
}
