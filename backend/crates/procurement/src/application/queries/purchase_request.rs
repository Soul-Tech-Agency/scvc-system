use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseRequestSummary {
    pub id: Uuid,
    pub number: String,
    pub status: String,
    pub item: String,
    pub version: i64,
}
