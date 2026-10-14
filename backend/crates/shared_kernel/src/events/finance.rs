use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurchaseRegistered {
    pub purchase_id: Uuid,
    pub company_id: Uuid,
    pub producer_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub occurred_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputPurchaseItem {
    pub product_id: Uuid,
    pub quantity: i64,
    pub cost: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputPurchaseRegistered {
    pub input_purchase_id: Uuid,
    pub company_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub items: Vec<InputPurchaseItem>,
}

impl_event!(PurchaseRegistered, InputPurchaseRegistered);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::assert_round_trip;

    #[test]
    fn every_finance_event_round_trips_through_an_envelope() {
        assert_round_trip(PurchaseRegistered {
            purchase_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            producer_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            harvest_id: Some(Uuid::now_v7()),
            quantity: i64::MAX,
            occurred_at: Utc::now(),
        });
        assert_round_trip(InputPurchaseRegistered {
            input_purchase_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            occurred_at: Utc::now(),
            items: vec![InputPurchaseItem {
                product_id: Uuid::now_v7(),
                quantity: 10,
                cost: 150_000,
            }],
        });
    }
}
