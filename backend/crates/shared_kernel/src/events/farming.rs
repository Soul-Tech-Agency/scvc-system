use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldApplicationItem {
    pub product_id: Uuid,
    pub quantity: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldApplicationStockRequested {
    pub application_id: Uuid,
    pub company_id: Uuid,
    pub harvest_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub items: Vec<FieldApplicationItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldApplicationReversalRequested {
    pub application_id: Uuid,
    pub company_id: Uuid,
}

impl_event!(
    FieldApplicationStockRequested,
    FieldApplicationReversalRequested,
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::assert_round_trip;

    #[test]
    fn every_farming_event_round_trips_through_an_envelope() {
        let id = Uuid::now_v7;

        assert_round_trip(FieldApplicationStockRequested {
            application_id: id(),
            company_id: id(),
            harvest_id: id(),
            occurred_at: Utc::now(),
            items: vec![FieldApplicationItem {
                product_id: id(),
                quantity: 10_000,
            }],
        });
        assert_round_trip(FieldApplicationReversalRequested {
            application_id: id(),
            company_id: id(),
        });
    }
}
