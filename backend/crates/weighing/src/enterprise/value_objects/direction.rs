use shared_kernel::value_objects::TicketStockKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Inbound,
    Outbound,
}

text_enum!(Direction, "direction", "Sentido inválido. Use inbound (entrada) ou outbound (saída).", {
    Inbound => "inbound",
    Outbound => "outbound",
});

impl Direction {
    pub fn stock_kind(&self) -> TicketStockKind {
        match self {
            Direction::Inbound => TicketStockKind::Entry,
            Direction::Outbound => TicketStockKind::Exit,
        }
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;

    #[test]
    fn round_trips_through_its_stored_text() {
        for direction in Direction::ALL {
            assert_eq!(direction.as_str().parse::<Direction>().unwrap(), *direction);
        }
    }

    #[test]
    fn rejects_an_unknown_text_on_the_direction_field() {
        assert!(matches!(
            "entrada".parse::<Direction>(),
            Err(DomainError::Invalid {
                field: "direction",
                ..
            })
        ));
    }

    #[test]
    fn an_inbound_ticket_is_an_entry_and_an_outbound_one_an_exit() {
        assert_eq!(Direction::Inbound.stock_kind(), TicketStockKind::Entry);
        assert_eq!(Direction::Outbound.stock_kind(), TicketStockKind::Exit);
    }
}
