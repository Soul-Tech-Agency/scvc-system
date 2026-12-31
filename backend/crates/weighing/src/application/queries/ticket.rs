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
pub struct ExitTicketSummary {
    pub id: Uuid,
    pub scale_code: String,
    /// The ticket has a harvest of its own.
    pub harvest_chosen: bool,
    /// A change at the scale was applied to it: posted again where it was, it has that harvest
    /// without anybody choosing.
    pub redone_by_scale: bool,
    /// In the stock, with nothing being undone or posted again.
    pub posted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeighedMonth {
    pub month: NaiveDate,
    pub inbound_grams: i64,
    pub outbound_grams: i64,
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
    /// It may redo a ticket deleted at the scale and not reviewed: nothing posts it until then.
    pub old_one_in_review: bool,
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
