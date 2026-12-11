use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceTicketSummary {
    pub id: Uuid,
    pub scale_code: String,
    pub direction: String,
    pub third_party: bool,
    pub net_weight_kg: i32,
    pub final_weight_grams: Option<i64>,
    pub owner_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub stock_status: String,
    pub stock_movement_id: Option<Uuid>,
    pub moisture_values: Vec<Decimal>,
    pub second_weighing_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseTicketSummary {
    pub id: Uuid,
    pub scale_code: String,
    pub direction: String,
    pub third_party: bool,
    pub final_weight_grams: Option<i64>,
    pub owner_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub stock_status: String,
    pub stock_movement_id: Option<Uuid>,
    pub removed: bool,
    pub second_weighing_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceTicketCursor {
    pub second_weighing_at: DateTime<Utc>,
    pub id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceTicketSearch {
    pub owner_id: Uuid,
    pub product_id: Uuid,
    pub from: NaiveDate,
    pub until: NaiveDate,
    pub after: Option<ServiceTicketCursor>,
    pub limit: u8,
}

pub const MAX_SERVICE_TICKET_PAGE: u8 = 200;

pub const MAX_PRODUCER_PURCHASE_TICKETS: u8 = 100;
