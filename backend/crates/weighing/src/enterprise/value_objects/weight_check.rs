use chrono::{DateTime, Utc};
use uuid::Uuid;

/// Who said that a very heavy gross weight is right, and which weight it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeightCheck {
    pub at: DateTime<Utc>,
    pub user_id: Uuid,
    pub gross_weight_kg: i32,
}
