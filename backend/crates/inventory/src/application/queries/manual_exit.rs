use chrono::{DateTime, Utc};
use uuid::Uuid;

/// A manual `Exit` of the company's own stock, not reversed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualExitSummary {
    pub id: Uuid,
    pub product_id: Uuid,
    pub counterparty_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
    /// What left, above 0, in the product's smallest unit (grams for a grain).
    pub quantity: i64,
}
