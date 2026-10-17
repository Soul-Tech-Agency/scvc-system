#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommissionStatus {
    Pending,
    Earned,
    Canceled,
    Reverted,
}

text_enum!(CommissionStatus, "status", "Situação inválida: use pending, earned, canceled ou reverted.", {
    Pending => "pending",
    Earned => "earned",
    Canceled => "canceled",
    Reverted => "reverted",
});

impl CommissionStatus {
    pub fn counts(&self) -> bool {
        matches!(self, CommissionStatus::Earned | CommissionStatus::Reverted)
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
}
