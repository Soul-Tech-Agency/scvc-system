use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketSummary {
    pub id: Uuid,
    pub scale_code: String,
    pub direction: String,
    pub net_weight_kg: i32,
    pub carrier_id: Option<Uuid>,
    pub tractor_plate: Option<String>,
    pub trailer_plates: Vec<String>,
    pub second_weighing_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboundTotal {
    pub product_id: Uuid,
    pub final_kg: i64,
    pub final_kg_with_moisture: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedExitSummary {
    pub id: Uuid,
    pub scale_code: String,
    pub product_id: Uuid,
    pub quantity_grams: i64,
    pub customer_id: Option<Uuid>,
    pub second_weighing_at: DateTime<Utc>,
}
