use serde::Serialize;
use utoipa::ToSchema;

use crate::enterprise::value_objects::{Direction, StockStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TicketDirection {
    Inbound,
    Outbound,
}

impl From<Direction> for TicketDirection {
    fn from(value: Direction) -> Self {
        match value {
            Direction::Inbound => Self::Inbound,
            Direction::Outbound => Self::Outbound,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TicketStockStatus {
    Skipped,
    AwaitingLinks,
    Requested,
    Posted,
    Rejected,
    ReversalRequested,
    Reverted,
}

impl From<StockStatus> for TicketStockStatus {
    fn from(value: StockStatus) -> Self {
        match value {
            StockStatus::Skipped => Self::Skipped,
            StockStatus::AwaitingLinks => Self::AwaitingLinks,
            StockStatus::Requested => Self::Requested,
            StockStatus::Posted => Self::Posted,
            StockStatus::Rejected => Self::Rejected,
            StockStatus::ReversalRequested => Self::ReversalRequested,
            StockStatus::Reverted => Self::Reverted,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text<T: Serialize>(value: T) -> String {
        serde_json::to_value(value)
            .unwrap()
            .as_str()
            .unwrap()
            .to_string()
    }

    #[test]
    fn serializes_every_value_as_stored() {
        for direction in [Direction::Inbound, Direction::Outbound] {
            assert_eq!(text(TicketDirection::from(direction)), direction.as_str());
        }
        for status in [
            StockStatus::Skipped,
            StockStatus::AwaitingLinks,
            StockStatus::Requested,
            StockStatus::Posted,
            StockStatus::Rejected,
            StockStatus::ReversalRequested,
            StockStatus::Reverted,
        ] {
            assert_eq!(text(TicketStockStatus::from(status)), status.as_str());
        }
    }
}
