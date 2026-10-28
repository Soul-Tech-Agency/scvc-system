use chrono::{DateTime, FixedOffset};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Inbound,
    Outbound,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Direction::Inbound => "inbound",
            Direction::Outbound => "outbound",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Code {
    pub external_id: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartnerType {
    Producer,
    Customer,
    Carrier,
    Driver,
    GrainMerchant,
}

impl PartnerType {
    pub fn as_str(self) -> &'static str {
        match self {
            PartnerType::Producer => "producer",
            PartnerType::Customer => "customer",
            PartnerType::Carrier => "carrier",
            PartnerType::Driver => "driver",
            PartnerType::GrainMerchant => "grain_merchant",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Participant {
    pub partner_type: PartnerType,
    pub external_id: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Discount {
    pub external_id: String,
    pub name: Option<String>,
    pub measured_value: Option<Decimal>,
    pub discount_percentage: Option<Decimal>,
    pub weight_kg: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScaleTicket {
    pub external_id: String,
    pub scale_code: String,
    pub direction: Direction,
    pub tare_weight_kg: i32,
    pub gross_weight_kg: i32,
    pub first_weighing_at: DateTime<FixedOffset>,
    pub second_weighing_at: DateTime<FixedOffset>,
    pub tractor_plate: Option<String>,
    pub trailer_plates: Vec<String>,
    pub product: Option<Code>,
    pub participants: Vec<Participant>,
    pub discounts: Vec<Discount>,
    pub third_party: bool,
}
