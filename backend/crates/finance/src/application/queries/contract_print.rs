use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractPrintKind {
    Purchase,
    Sale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractPrintPricing {
    Fixed {
        price_per_sack: i64,
    },
    ToBeFixed,
    /// A contract by value whose loads take the lousa.
    BoardPrice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractPrintModality {
    Term,
    OnFixation,
    OnDelivery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractPrintCommission {
    PerSack { cents: i64 },
    Percentage { hundredths: i64 },
    Fixed { cents: i64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContractPrintBrokerage {
    pub broker_id: Uuid,
    pub commission: ContractPrintCommission,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractForPrint {
    pub id: Uuid,
    pub kind: ContractPrintKind,
    pub number: Option<String>,
    pub partner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Uuid,
    /// `None` in a contract by value.
    pub quantity_grams: Option<i64>,
    pub pricing: ContractPrintPricing,
    pub premium_per_sack: Option<i64>,
    pub total_value: Option<i64>,
    pub payment_modality: ContractPrintModality,
    pub payment_term_days: Option<u32>,
    pub payment_due_on: Option<NaiveDate>,
    pub delivery_from: NaiveDate,
    pub delivery_until: NaiveDate,
    pub notes: Option<String>,
    pub brokerage: Option<ContractPrintBrokerage>,
    pub created_at: DateTime<Utc>,
    pub closed: bool,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractPrintPick {
    pub id: Uuid,
    pub number: Option<String>,
    pub partner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Uuid,
    pub quantity_grams: Option<i64>,
    pub agreed_value: Option<i64>,
    pub closed: bool,
    pub created_at: DateTime<Utc>,
}
