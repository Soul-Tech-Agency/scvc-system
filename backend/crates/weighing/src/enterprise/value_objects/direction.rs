use shared_kernel::DomainError;
use shared_kernel::value_objects::TicketStockKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    Inbound,
    Outbound,
}

impl Direction {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Inbound => "inbound",
            Self::Outbound => "outbound",
        }
    }

    pub(crate) fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "inbound" => Ok(Self::Inbound),
            "outbound" => Ok(Self::Outbound),
            _ => Err(DomainError::invalid("direction", "Sentido inválido.")),
        }
    }

    pub(crate) fn stock_kind(&self) -> TicketStockKind {
        match self {
            Self::Inbound => TicketStockKind::Entry,
            Self::Outbound => TicketStockKind::Exit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_its_stored_values_and_maps_to_the_stock_kind() {
        for direction in [Direction::Inbound, Direction::Outbound] {
            assert_eq!(Direction::parse(direction.as_str()).ok(), Some(direction));
        }
        assert_eq!(Direction::Inbound.stock_kind(), TicketStockKind::Entry);
        assert_eq!(Direction::Outbound.stock_kind(), TicketStockKind::Exit);
        assert!(matches!(
            Direction::parse("in"),
            Err(DomainError::Invalid {
                field: "direction",
                ..
            })
        ));
    }
}
