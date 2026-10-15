#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StockStatus {
    Skipped,
    AwaitingLinks,
    Requested,
    Posted,
    Rejected,
    ReversalRequested,
    Reverted,
}

text_enum!(StockStatus, "stock_status", "Situação no estoque inválida.", {
    Skipped => "skipped",
    AwaitingLinks => "awaiting_links",
    Requested => "requested",
    Posted => "posted",
    Rejected => "rejected",
    ReversalRequested => "reversal_requested",
    Reverted => "reverted",
});

impl StockStatus {
    pub fn in_stock(&self) -> bool {
        matches!(
            self,
            StockStatus::Requested | StockStatus::Posted | StockStatus::ReversalRequested
        )
    }

    pub fn holds_movement(&self) -> bool {
        matches!(self, StockStatus::Posted | StockStatus::ReversalRequested)
    }

    pub fn may_keep_rejection(&self) -> bool {
        matches!(
            self,
            StockStatus::Rejected
                | StockStatus::Posted
                | StockStatus::ReversalRequested
                | StockStatus::Reverted
        )
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;

    #[test]
    fn round_trips_through_its_stored_text() {
        for status in StockStatus::ALL {
            assert_eq!(status.as_str().parse::<StockStatus>().unwrap(), *status);
        }
    }

    #[test]
    fn rejects_an_unknown_text() {
        assert!(matches!(
            "lancado".parse::<StockStatus>(),
            Err(DomainError::Invalid {
                field: "stock_status",
                ..
            })
        ));
    }

    #[test]
    fn only_requested_posted_and_reversal_requested_are_in_the_stock() {
        let in_stock: Vec<StockStatus> = StockStatus::ALL
            .iter()
            .copied()
            .filter(StockStatus::in_stock)
            .collect();

        assert_eq!(
            in_stock,
            [
                StockStatus::Requested,
                StockStatus::Posted,
                StockStatus::ReversalRequested
            ]
        );
    }
}
