#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommissionStatus {
    Pending,
    Earned,
    Canceled,
    Reverted,
    /// Taken back by its `finance.commission_reversals` row (ADR 0037 R2 12.2), for good. Only
    /// read: nothing writes it yet.
    Reversed,
}

text_enum!(CommissionStatus, "status", "Situação inválida: use pending, earned, canceled, reverted ou reversed.", {
    Pending => "pending",
    Earned => "earned",
    Canceled => "canceled",
    Reverted => "reverted",
    Reversed => "reversed",
});

impl CommissionStatus {
    pub fn counts(&self) -> bool {
        matches!(self, CommissionStatus::Earned | CommissionStatus::Reverted)
    }

    /// Whether it is still the commission of its delivery: neither canceled nor reversed.
    pub fn is_active(&self) -> bool {
        !matches!(
            self,
            CommissionStatus::Canceled | CommissionStatus::Reversed
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(CommissionStatus);

    #[test]
    fn only_earned_and_reverted_commissions_count_on_the_payable() {
        let counting: Vec<CommissionStatus> = CommissionStatus::ALL
            .iter()
            .copied()
            .filter(CommissionStatus::counts)
            .collect();

        assert_eq!(
            counting,
            [CommissionStatus::Earned, CommissionStatus::Reverted]
        );
    }

    #[test]
    fn a_canceled_or_reversed_commission_is_not_its_deliverys_any_more() {
        let inactive: Vec<CommissionStatus> = CommissionStatus::ALL
            .iter()
            .copied()
            .filter(|status| !status.is_active())
            .collect();

        assert_eq!(
            inactive,
            [CommissionStatus::Canceled, CommissionStatus::Reversed]
        );
    }
}
