use chrono::{DateTime, Utc};
use uuid::Uuid;

/// Who said that a ticket with a single kind of discount is right, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SingleDiscountApproval {
    pub at: DateTime<Utc>,
    pub user_id: Uuid,
    pub reason: String,
}
