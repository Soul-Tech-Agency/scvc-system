use chrono::NaiveDate;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleSummaryItem {
    pub quantity: i64,
    pub price_per_sack: i64,
    pub value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleSummaryInstallment {
    pub due_on: NaiveDate,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleSummaryFreight {
    pub terms: String,
    pub carrier_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleSummary {
    pub id: Uuid,
    pub version: i64,
    pub buyer_id: Option<Uuid>,
    pub product_id: Uuid,
    pub quantity: i64,
    pub sold_on: NaiveDate,
    pub ticket_id: Option<Uuid>,
    pub status: String,
    pub fully_priced: bool,
    pub items: Vec<SaleSummaryItem>,
    pub value: i64,
    pub installments: Vec<SaleSummaryInstallment>,
    pub freight: Option<SaleSummaryFreight>,
    pub contract_buyer_ids: Vec<Uuid>,
}
