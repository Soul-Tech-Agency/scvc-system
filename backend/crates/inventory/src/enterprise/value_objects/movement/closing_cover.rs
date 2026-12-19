use uuid::Uuid;

/// ADR 0052 A5: a ticket exit of the company's own grain stock that a closing
/// with the choice "Cobrir com entrada" nets against its adjustment. Known only
/// while the exit is registered; never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NettedSurplus {
    closing_id: Uuid,
}

impl NettedSurplus {
    pub fn new(closing_id: Uuid) -> Self {
        Self { closing_id }
    }

    pub fn closing_id(&self) -> Uuid {
        self.closing_id
    }
}

/// ADR 0052 A7: why a cover entry was refused, whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverRefusal {
    Settled,
    Exceeds { remaining: i64 },
}

/// ADR 0052 A7: an increase adjustment of the company's own grain stock that
/// covers the negative of a closing's "Cobrir com entrada" line, capped at what
/// is left of it. Known only while the entry is registered; never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegativeCover {
    closing_id: Uuid,
    negative_quantity: i64,
    remaining: Option<i64>,
}

impl NegativeCover {
    pub fn new(closing_id: Uuid, negative_quantity: i64) -> Self {
        Self {
            closing_id,
            negative_quantity,
            remaining: None,
        }
    }

    pub fn closing_id(&self) -> Uuid {
        self.closing_id
    }

    /// What was left to cover when the entry was applied, under the lock.
    pub fn remaining(&self) -> Option<i64> {
        self.remaining
    }

    pub fn with_remaining(self, remaining: i64) -> Self {
        Self {
            remaining: Some(remaining),
            ..self
        }
    }

    /// ADR 0052 A7.1 R1: what is left to cover with the balance at `balance`
    /// and `covered` already posted by this closing's cover entries not
    /// reversed: the closing's negative less what was covered, or less when the
    /// balance is nearer 0.
    pub fn remaining_at(&self, balance: i64, covered: i64) -> i64 {
        self.negative_quantity
            .saturating_sub(covered)
            .min(balance.saturating_neg().max(0))
            .max(0)
    }

    /// The remainder an entry of `quantity` may cover, or why it is refused.
    pub fn admit(&self, quantity: i64, balance: i64, covered: i64) -> Result<i64, CoverRefusal> {
        let remaining = self.remaining_at(balance, covered);
        if remaining == 0 {
            Err(CoverRefusal::Settled)
        } else if quantity > remaining {
            Err(CoverRefusal::Exceeds { remaining })
        } else {
            Ok(remaining)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cover(negative: i64) -> NegativeCover {
        NegativeCover::new(Uuid::now_v7(), negative)
    }

    #[test]
    fn an_entry_equal_to_the_remaining_negative_is_admitted() {
        assert_eq!(
            cover(24_414_000).admit(24_414_000, -24_414_000, 0),
            Ok(24_414_000)
        );
    }

    #[test]
    fn an_entry_above_the_remaining_negative_is_refused_with_the_remainder() {
        assert_eq!(
            cover(24_414_000).admit(24_414_001, -24_414_000, 0),
            Err(CoverRefusal::Exceeds {
                remaining: 24_414_000
            })
        );
    }

    #[test]
    fn the_remainder_shrinks_as_entries_bring_the_balance_toward_zero() {
        assert_eq!(cover(10_000).remaining_at(-4_000, 0), 4_000);
        assert_eq!(
            cover(10_000).admit(5_000, -4_000, 0),
            Err(CoverRefusal::Exceeds { remaining: 4_000 })
        );
    }

    #[test]
    fn a_balance_deeper_than_the_closing_line_is_capped_at_the_line() {
        assert_eq!(cover(10_000).remaining_at(-15_000, 0), 10_000);
    }

    #[test]
    fn a_balance_at_or_above_zero_is_settled() {
        assert_eq!(cover(10_000).admit(1, 0, 0), Err(CoverRefusal::Settled));
        assert_eq!(cover(10_000).admit(1, 500, 0), Err(CoverRefusal::Settled));
    }

    #[test]
    fn the_lowest_balance_never_overflows() {
        assert_eq!(cover(10_000).remaining_at(i64::MIN, 0), 10_000);
    }

    #[test]
    fn what_was_already_covered_comes_off_the_closing_line() {
        assert_eq!(cover(10_000).remaining_at(-20_000, 10_000), 0);
        assert_eq!(
            cover(10_000).admit(1, -20_000, 10_000),
            Err(CoverRefusal::Settled)
        );
        assert_eq!(cover(10_000).remaining_at(-20_000, 4_000), 6_000);
    }

    #[test]
    fn more_covered_than_the_line_never_goes_below_zero() {
        assert_eq!(cover(10_000).remaining_at(-20_000, 15_000), 0);
    }
}
