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
