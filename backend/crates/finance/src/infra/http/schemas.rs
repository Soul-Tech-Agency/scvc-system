use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

macro_rules! schema_enum {
    ($name:ident { $($variant:ident),+ $(,)? }) => {
        #[allow(dead_code)]
        #[derive(Serialize, Deserialize, ToSchema)]
        #[serde(rename_all = "snake_case")]
        pub(crate) enum $name {
            $($variant,)+
        }
    };
}

schema_enum!(AccountKind { Bank, Cash });
schema_enum!(CashDirection { In, Out });
schema_enum!(TitleKind {
    Payable,
    Receivable
});
schema_enum!(CategoryKind { Expense, Income });
schema_enum!(TitleOrigin {
    Manual,
    Purchase,
    Sale,
    Fixation,
    Withdrawal,
    Freight,
    InputPurchase
});
schema_enum!(InstallmentStatus {
    Open,
    Partial,
    Settled
});
schema_enum!(TitleStatusFilter {
    Open,
    Overdue,
    Settled
});
schema_enum!(TransactionOrigin {
    Manual,
    Settlement,
    Transfer
});
schema_enum!(CommercialStatus {
    Pending,
    Priced,
    Canceled,
    Reverted
});
schema_enum!(InputPurchaseStatus {
    Registered,
    Canceled,
    Reverted
});
schema_enum!(FreightTerms { Cif, Fob });
schema_enum!(FreightMethod {
    PerKm,
    PerTon,
    PerHour,
    Fixed
});
schema_enum!(SaleSource { Exit, Transfer });

#[cfg(test)]
mod tests {
    use utoipa::PartialSchema;
    use uuid::Uuid;

    use crate::enterprise::value_objects as domain;

    fn values<T: PartialSchema>() -> Vec<String> {
        let schema = serde_json::to_value(T::schema()).unwrap();
        schema["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect()
    }

    fn stored(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    #[test]
    fn every_schema_lists_exactly_the_stored_values() {
        use domain::{
            AccountKind as A, CashDirection as D, CategoryKind as C, CommercialStatus as S,
            FreightMethod as M, FreightTerms as F, InputPurchaseStatus as I,
            InstallmentStatus as N, SaleSource as O, TitleKind as K, TitleStatusFilter as L,
        };
        let id = Uuid::now_v7();
        let cases: Vec<(Vec<String>, Vec<&str>)> = vec![
            (
                values::<super::AccountKind>(),
                vec![A::Bank.as_str(), A::Cash.as_str()],
            ),
            (
                values::<super::CashDirection>(),
                vec![D::In.as_str(), D::Out.as_str()],
            ),
            (
                values::<super::TitleKind>(),
                vec![K::Payable.as_str(), K::Receivable.as_str()],
            ),
            (
                values::<super::CategoryKind>(),
                vec![C::Expense.as_str(), C::Income.as_str()],
            ),
            (
                values::<super::TitleOrigin>(),
                [
                    domain::TitleOrigin::Manual,
                    domain::TitleOrigin::Purchase(id),
                    domain::TitleOrigin::Sale(id),
                    domain::TitleOrigin::Fixation(id),
                    domain::TitleOrigin::Withdrawal(id),
                    domain::TitleOrigin::Freight(id),
                    domain::TitleOrigin::InputPurchase(id),
                ]
                .iter()
                .map(|o| o.as_str())
                .collect(),
            ),
            (
                values::<super::InstallmentStatus>(),
                vec![N::Open.as_str(), N::Partial.as_str(), N::Settled.as_str()],
            ),
            (
                values::<super::TitleStatusFilter>(),
                vec![L::Open.as_str(), L::Overdue.as_str(), L::Settled.as_str()],
            ),
            (
                values::<super::TransactionOrigin>(),
                [
                    domain::TransactionOrigin::Manual(id),
                    domain::TransactionOrigin::Settlement(id),
                    domain::TransactionOrigin::Transfer(id),
                ]
                .iter()
                .map(|o| o.as_str())
                .collect(),
            ),
            (
                values::<super::CommercialStatus>(),
                vec![
                    S::Pending.as_str(),
                    S::Priced.as_str(),
                    S::Canceled.as_str(),
                    S::Reverted.as_str(),
                ],
            ),
            (
                values::<super::InputPurchaseStatus>(),
                vec![
                    I::Registered.as_str(),
                    I::Canceled.as_str(),
                    I::Reverted.as_str(),
                ],
            ),
            (
                values::<super::FreightTerms>(),
                vec![F::Cif.as_str(), F::Fob.as_str()],
            ),
            (
                values::<super::FreightMethod>(),
                vec![
                    M::PerKm.as_str(),
                    M::PerTon.as_str(),
                    M::PerHour.as_str(),
                    M::Fixed.as_str(),
                ],
            ),
            (
                values::<super::SaleSource>(),
                vec![O::Exit.as_str(), O::Transfer.as_str()],
            ),
        ];

        for (schema, domain) in cases {
            assert_eq!(schema, stored(&domain));
        }
    }
}
