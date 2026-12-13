use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::events::Event;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketScaleRemovalToReview {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub ticket_id: Uuid,
    pub scale_code: String,
}

impl Event for TicketScaleRemovalToReview {
    const TYPE: &'static str = "TicketScaleRemovalToReview";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScaleAutoReversalCapReached {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub daily_cap: i64,
}

impl Event for ScaleAutoReversalCapReached {
    const TYPE: &'static str = "ScaleAutoReversalCapReached";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScaleAutoReversalsSummarized {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub day: NaiveDate,
    pub ticket_count: i64,
    pub scale_codes: Vec<String>,
}

impl Event for ScaleAutoReversalsSummarized {
    const TYPE: &'static str = "ScaleAutoReversalsSummarized";
}
