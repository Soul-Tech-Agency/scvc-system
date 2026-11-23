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

    pub(crate) fn parse_list(value: &str) -> Result<Vec<Self>, DomainError> {
        if value.split(',').count() > ALL.len() {
            return Err(DomainError::invalid(
                "stock_status",
                "Situação no estoque inválida.",
            ));
        }
        let mut statuses = Vec::new();
        for part in value.split(',') {
            let status = Self::parse(part)?;
            if !statuses.contains(&status) {
                statuses.push(status);
            }
        }
        Ok(statuses)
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
    fn parses_a_comma_separated_list() {
        assert_eq!(
            StockStatus::parse_list("awaiting_links,rejected").ok(),
            Some(vec![StockStatus::AwaitingLinks, StockStatus::Rejected])
        );
        assert_eq!(
            StockStatus::parse_list("posted").ok(),
            Some(vec![StockStatus::Posted])
        );
        assert_eq!(
            StockStatus::parse_list("rejected,rejected").ok(),
            Some(vec![StockStatus::Rejected])
        );
        let every = ALL.map(|s| s.as_str()).join(",");
        assert_eq!(StockStatus::parse_list(&every).ok(), Some(ALL.to_vec()));
    }

    #[test]
    fn refuses_an_unknown_or_empty_value_and_more_than_seven() {
        assert!(StockStatus::parse_list("posted,done").is_err());
        assert!(StockStatus::parse_list("posted,").is_err());
        assert!(StockStatus::parse_list("").is_err());
        let eight = [ALL.map(|s| s.as_str()).join(","), "posted".into()].join(",");
        assert!(StockStatus::parse_list(&eight).is_err());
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
