use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq)]
pub struct CompanyDashboard {
    pub user_id: Uuid,
    pub layout: serde_json::Value,
    pub updated_at: DateTime<Utc>,
}
