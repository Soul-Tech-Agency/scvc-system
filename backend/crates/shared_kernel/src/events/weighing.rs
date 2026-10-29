use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::value_objects::TicketStockKind;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketStockRequested {
    pub ticket_id: Uuid,
    pub company_id: Uuid,
    pub kind: TicketStockKind,
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub counterparty_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub quantity_grams: i64,
    pub occurred_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketStockReversalRequested {
    pub ticket_id: Uuid,
    pub company_id: Uuid,
    pub movement_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketsAwaitingStockDetected {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub ticket_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketRemovedAtScaleDetected {
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub scale_name: String,
    pub responsible_user_id: Uuid,
    pub ticket_id: Uuid,
    pub scale_code: String,
}

impl_event!(
    TicketStockRequested,
    TicketStockReversalRequested,
    TicketsAwaitingStockDetected,
    TicketRemovedAtScaleDetected,
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::assert_round_trip;

    #[test]
    fn every_weighing_event_round_trips_through_an_envelope() {
        let id = Uuid::now_v7;

        assert_round_trip(TicketStockRequested {
            ticket_id: id(),
            company_id: id(),
            kind: TicketStockKind::Exit,
            product_id: id(),
            owner_id: None,
            counterparty_id: Some(id()),
            harvest_id: None,
            quantity_grams: 32_450_000,
            occurred_at: Utc::now(),
        });
        assert_round_trip(TicketStockReversalRequested {
            ticket_id: id(),
            company_id: id(),
            movement_id: id(),
        });
        assert_round_trip(TicketsAwaitingStockDetected {
            company_id: id(),
            scale_id: id(),
            scale_name: "Balança 1".to_string(),
            responsible_user_id: id(),
            ticket_count: 3,
        });
        assert_round_trip(TicketRemovedAtScaleDetected {
            company_id: id(),
            scale_id: id(),
            scale_name: "Balança 1".to_string(),
            responsible_user_id: id(),
            ticket_id: id(),
            scale_code: "48213".to_string(),
        });
    }
}
