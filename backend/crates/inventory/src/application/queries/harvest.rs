use chrono::NaiveDate;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarvestSummary {
    pub id: Uuid,
    pub name: String,
    pub crop: String,
    pub season: Option<String>,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
}
