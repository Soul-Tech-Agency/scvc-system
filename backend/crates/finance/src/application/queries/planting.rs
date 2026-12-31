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
    pub amount: i64,
    pub payroll: bool,
}
