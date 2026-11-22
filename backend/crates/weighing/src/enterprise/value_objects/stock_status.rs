use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StockStatus {
    Skipped,
    AwaitingLinks,
    Requested,
    Posted,
    Rejected,
    ReversalRequested,
    Reverted,
}

const ALL: [StockStatus; 7] = [
    StockStatus::Skipped,
    StockStatus::AwaitingLinks,
    StockStatus::Requested,
    StockStatus::Posted,
    StockStatus::Rejected,
    StockStatus::ReversalRequested,
    StockStatus::Reverted,
];

impl StockStatus {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Skipped => "skipped",
            Self::AwaitingLinks => "awaiting_links",
            Self::Requested => "requested",
            Self::Posted => "posted",
            Self::Rejected => "rejected",
            Self::ReversalRequested => "reversal_requested",
            Self::Reverted => "reverted",
        }
    }

    pub(crate) fn parse(value: &str) -> Result<Self, DomainError> {
        ALL.into_iter()
            .find(|status| status.as_str() == value)
            .ok_or_else(|| DomainError::invalid("stock_status", "Situação no estoque inválida."))
    }

    pub(crate) fn in_stock(&self) -> bool {
        matches!(
            self,
            Self::Requested | Self::Posted | Self::ReversalRequested
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_stored_value() {
        for status in ALL {
            assert_eq!(StockStatus::parse(status.as_str()).ok(), Some(status));
        }
        assert!(StockStatus::parse("pending").is_err());
    }

    #[test]
    fn only_requested_posted_and_reversal_requested_are_in_the_stock() {
        let in_stock: Vec<_> = ALL.into_iter().filter(StockStatus::in_stock).collect();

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
