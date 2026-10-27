#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockStatus {
    Requested,
    Posted,
    Rejected,
    ReversalRequested,
    Canceled,
}

text_enum!(StockStatus, "stock_status", "Situação no estoque inválida.", {
    Requested => "requested",
    Posted => "posted",
    Rejected => "rejected",
    ReversalRequested => "reversal_requested",
    Canceled => "canceled",
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_status_round_trips_through_its_stored_value() {
        assert_eq!(StockStatus::ALL.len(), 5);
        for status in StockStatus::ALL {
            assert_eq!(status.as_str().parse::<StockStatus>().unwrap(), *status);
        }
    }
}
