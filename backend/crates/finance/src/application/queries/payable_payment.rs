use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PayableExpense {
    Title(Uuid),
    InputPurchase(Uuid),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayablePayment {
    Open,
    Partial,
    Paid,
}

impl PayablePayment {
    pub fn of(amount: i64, settled_amount: i64) -> Self {
        if settled_amount <= 0 {
            Self::Open
        } else if settled_amount < amount {
            Self::Partial
        } else {
            Self::Paid
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_whole_amount_settled_is_paid() {
        for (settled_amount, expected) in [
            (0, PayablePayment::Open),
            (1, PayablePayment::Partial),
            (99_999, PayablePayment::Partial),
            (100_000, PayablePayment::Paid),
        ] {
            assert_eq!(PayablePayment::of(100_000, settled_amount), expected);
        }
    }
}
