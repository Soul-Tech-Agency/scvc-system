macro_rules! stored_enum {
    ($name:ident, $field:literal, $message:literal, { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub(crate) enum $name {
            $($variant,)+
        }

        impl $name {
            pub(crate) fn as_str(&self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }

            #[allow(dead_code)]
            pub(crate) fn parse(value: &str) -> Result<Self, shared_kernel::DomainError> {
                match value {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(shared_kernel::DomainError::invalid($field, $message)),
                }
            }
        }
    };
}

pub(crate) mod brasilia;
pub(crate) mod money;
pub(crate) mod rules;

stored_enum!(AccountKind, "kind", "Tipo de conta inválido.", {
    Bank => "bank",
    Cash => "cash",
});

stored_enum!(CashDirection, "direction", "Direção inválida.", {
    In => "in",
    Out => "out",
});

stored_enum!(TitleKind, "kind", "Tipo de título inválido.", {
    Payable => "payable",
    Receivable => "receivable",
});

stored_enum!(CategoryKind, "kind", "Tipo de categoria inválido.", {
    Expense => "expense",
    Income => "income",
});

stored_enum!(SystemCategory, "system_key", "Categoria do sistema inválida.", {
    GrainPurchase => "grain_purchase",
    GrainSale => "grain_sale",
    Freight => "freight",
    DryingCleaningFee => "drying_cleaning_fee",
});

stored_enum!(CommercialStatus, "status", "Situação inválida.", {
    Pending => "pending",
    Priced => "priced",
    Canceled => "canceled",
    Reverted => "reverted",
});

stored_enum!(InputPurchaseStatus, "status", "Situação inválida.", {
    Registered => "registered",
    Canceled => "canceled",
    Reverted => "reverted",
});

stored_enum!(FreightTerms, "terms", "Modalidade de frete inválida.", {
    Cif => "cif",
    Fob => "fob",
});

stored_enum!(FreightMethod, "method", "Forma de cálculo do frete inválida.", {
    PerKm => "per_km",
    PerTon => "per_ton",
    PerHour => "per_hour",
    Fixed => "fixed",
});

stored_enum!(SaleSource, "source", "Origem da venda inválida.", {
    Exit => "exit",
    Transfer => "transfer",
});

stored_enum!(InstallmentStatus, "status", "Situação da parcela inválida.", {
    Open => "open",
    Partial => "partial",
    Settled => "settled",
});

stored_enum!(TitleStatusFilter, "status", "Situação inválida: use open, overdue ou settled.", {
    Open => "open",
    Overdue => "overdue",
    Settled => "settled",
});

impl SystemCategory {
    pub(crate) const ALL: [SystemCategory; 4] = [
        SystemCategory::GrainPurchase,
        SystemCategory::GrainSale,
        SystemCategory::Freight,
        SystemCategory::DryingCleaningFee,
    ];

    pub(crate) fn kind(&self) -> CategoryKind {
        match self {
            Self::GrainPurchase | Self::Freight => CategoryKind::Expense,
            Self::GrainSale | Self::DryingCleaningFee => CategoryKind::Income,
        }
    }

    pub(crate) fn default_name(&self) -> &'static str {
        match self {
            Self::GrainPurchase => "Compra de grão",
            Self::GrainSale => "Venda de grão",
            Self::Freight => "Frete",
            Self::DryingCleaningFee => "Taxa de secagem e limpeza",
        }
    }
}

impl TitleKind {
    pub(crate) fn category_kind(&self) -> CategoryKind {
        match self {
            Self::Payable => CategoryKind::Expense,
            Self::Receivable => CategoryKind::Income,
        }
    }

    pub(crate) fn cash_direction(&self) -> CashDirection {
        match self {
            Self::Payable => CashDirection::Out,
            Self::Receivable => CashDirection::In,
        }
    }
}

impl CashDirection {
    pub(crate) fn category_kind(&self) -> CategoryKind {
        match self {
            Self::In => CategoryKind::Income,
            Self::Out => CategoryKind::Expense,
        }
    }

    #[cfg(test)]
    pub(crate) fn signed(&self, amount: i64) -> i64 {
        match self {
            Self::In => amount,
            Self::Out => -amount,
        }
    }
}

pub(crate) const SUGGESTED_CATEGORIES: [(&str, CategoryKind); 7] = [
    ("Energia", CategoryKind::Expense),
    ("Salários", CategoryKind::Expense),
    ("Combustível", CategoryKind::Expense),
    ("Manutenção", CategoryKind::Expense),
    ("Impostos", CategoryKind::Expense),
    ("Outras despesas", CategoryKind::Expense),
    ("Outras receitas", CategoryKind::Income),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TransactionOrigin {
    Manual(uuid::Uuid),
    Settlement(uuid::Uuid),
    Transfer(uuid::Uuid),
}

impl TransactionOrigin {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Manual(_) => "manual",
            Self::Settlement(_) => "settlement",
            Self::Transfer(_) => "transfer",
        }
    }

    pub(crate) fn origin_id(&self) -> Option<uuid::Uuid> {
        match self {
            Self::Manual(_) => None,
            Self::Settlement(id) | Self::Transfer(id) => Some(*id),
        }
    }

    pub(crate) fn category_id(&self) -> Option<uuid::Uuid> {
        match self {
            Self::Manual(id) => Some(*id),
            _ => None,
        }
    }

    pub(crate) fn restore(
        origin: &str,
        origin_id: Option<uuid::Uuid>,
        category_id: Option<uuid::Uuid>,
    ) -> Result<Self, shared_kernel::DomainError> {
        let invalid = || shared_kernel::DomainError::invalid("origin", "Origem inválida.");
        match (origin, origin_id, category_id) {
            ("manual", None, Some(id)) => Ok(Self::Manual(id)),
            ("settlement", Some(id), None) => Ok(Self::Settlement(id)),
            ("transfer", Some(id), None) => Ok(Self::Transfer(id)),
            _ => Err(invalid()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TitleOrigin {
    Manual,
    Purchase(uuid::Uuid),
    Sale(uuid::Uuid),
    Fixation(uuid::Uuid),
    Withdrawal(uuid::Uuid),
    Freight(uuid::Uuid),
    InputPurchase(uuid::Uuid),
}

impl TitleOrigin {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Purchase(_) => "purchase",
            Self::Sale(_) => "sale",
            Self::Fixation(_) => "fixation",
            Self::Withdrawal(_) => "withdrawal",
            Self::Freight(_) => "freight",
            Self::InputPurchase(_) => "input_purchase",
        }
    }

    pub(crate) fn origin_id(&self) -> Option<uuid::Uuid> {
        match self {
            Self::Manual => None,
            Self::Purchase(id)
            | Self::Sale(id)
            | Self::Fixation(id)
            | Self::Withdrawal(id)
            | Self::Freight(id)
            | Self::InputPurchase(id) => Some(*id),
        }
    }

    pub(crate) fn restore(
        origin: &str,
        origin_id: Option<uuid::Uuid>,
    ) -> Result<Self, shared_kernel::DomainError> {
        let invalid = || shared_kernel::DomainError::invalid("origin", "Origem inválida.");
        match (origin, origin_id) {
            ("manual", None) => Ok(Self::Manual),
            ("purchase", Some(id)) => Ok(Self::Purchase(id)),
            ("sale", Some(id)) => Ok(Self::Sale(id)),
            ("fixation", Some(id)) => Ok(Self::Fixation(id)),
            ("withdrawal", Some(id)) => Ok(Self::Withdrawal(id)),
            ("freight", Some(id)) => Ok(Self::Freight(id)),
            ("input_purchase", Some(id)) => Ok(Self::InputPurchase(id)),
            _ => Err(invalid()),
        }
    }

    pub(crate) fn parse_kind(value: &str) -> Result<&'static str, shared_kernel::DomainError> {
        [
            "manual",
            "purchase",
            "sale",
            "fixation",
            "withdrawal",
            "freight",
            "input_purchase",
        ]
        .into_iter()
        .find(|known| *known == value)
        .ok_or_else(|| shared_kernel::DomainError::invalid("origin", "Origem inválida."))
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    #[test]
    fn stored_enums_round_trip_their_text() {
        for kind in [AccountKind::Bank, AccountKind::Cash] {
            assert_eq!(AccountKind::parse(kind.as_str()).ok(), Some(kind));
        }
        for status in [
            CommercialStatus::Pending,
            CommercialStatus::Priced,
            CommercialStatus::Canceled,
            CommercialStatus::Reverted,
        ] {
            assert_eq!(CommercialStatus::parse(status.as_str()).ok(), Some(status));
        }
        for method in [
            FreightMethod::PerKm,
            FreightMethod::PerTon,
            FreightMethod::PerHour,
            FreightMethod::Fixed,
        ] {
            assert_eq!(FreightMethod::parse(method.as_str()).ok(), Some(method));
        }
        assert!(CategoryKind::parse("other").is_err());
    }

    #[test]
    fn system_categories_have_their_kind_and_name() {
        assert_eq!(SystemCategory::Freight.kind(), CategoryKind::Expense);
        assert_eq!(
            SystemCategory::DryingCleaningFee.kind(),
            CategoryKind::Income
        );
        assert_eq!(SystemCategory::GrainSale.default_name(), "Venda de grão");
        for key in SystemCategory::ALL {
            assert_eq!(SystemCategory::parse(key.as_str()).ok(), Some(key));
        }
    }

    #[test]
    fn origins_round_trip_their_columns() {
        let id = Uuid::now_v7();
        for origin in [
            TitleOrigin::Manual,
            TitleOrigin::Purchase(id),
            TitleOrigin::Sale(id),
            TitleOrigin::Fixation(id),
            TitleOrigin::Withdrawal(id),
            TitleOrigin::Freight(id),
            TitleOrigin::InputPurchase(id),
        ] {
            assert_eq!(
                TitleOrigin::restore(origin.as_str(), origin.origin_id()).ok(),
                Some(origin)
            );
        }
        for origin in [
            TransactionOrigin::Manual(id),
            TransactionOrigin::Settlement(id),
            TransactionOrigin::Transfer(id),
        ] {
            assert_eq!(
                TransactionOrigin::restore(
                    origin.as_str(),
                    origin.origin_id(),
                    origin.category_id()
                )
                .ok(),
                Some(origin)
            );
        }
        assert!(TitleOrigin::restore("manual", Some(id)).is_err());
        assert!(TransactionOrigin::restore("manual", None, None).is_err());
    }

    #[test]
    fn directions_sign_amounts_and_match_category_kinds() {
        assert_eq!(CashDirection::In.signed(5), 5);
        assert_eq!(CashDirection::Out.signed(5), -5);
        assert_eq!(TitleKind::Payable.cash_direction(), CashDirection::Out);
        assert_eq!(TitleKind::Receivable.category_kind(), CategoryKind::Income);
        assert_eq!(CashDirection::Out.category_kind(), CategoryKind::Expense);
    }
}
