use chrono::NaiveDate;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantingExpense {
    pub planting_id: Uuid,
    pub kind: String,
    pub id: Uuid,
    pub description: String,
    pub category_name: Option<String>,
    pub date: NaiveDate,
    /// What it costs: its total less the discounts and what was never charged.
    pub amount: i64,
    /// The interest and fines paid on it, never part of `amount`.
    pub interest: i64,
    pub payroll: bool,
}
