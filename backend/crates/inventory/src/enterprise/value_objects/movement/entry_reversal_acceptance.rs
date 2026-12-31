use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

/// EST-12: a person read what undoing a ticket's entry does to the balance and accepted it. It
/// covers the undo that same person asks for soon after, when it leaves exactly this balance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryReversalAcceptance {
    pub company_id: Uuid,
    pub movement_id: Uuid,
    pub accepted_by: Uuid,
    /// Of the balance the grain was in, which a harvest correction may change later.
    pub harvest_id: Option<Uuid>,
    pub balance_after: i64,
    pub accepted_at: DateTime<Utc>,
}

impl EntryReversalAcceptance {
    pub const LASTS: TimeDelta = TimeDelta::minutes(10);

    /// The two moments may come from different clocks, so either may be a little ahead.
    pub fn holds_at(&self, asked_at: DateTime<Utc>) -> bool {
        (asked_at - self.accepted_at).abs() <= Self::LASTS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_holds_for_ten_minutes_and_not_a_second_more() {
        let accepted_at = Utc::now();
        let acceptance = EntryReversalAcceptance {
            company_id: Uuid::now_v7(),
            movement_id: Uuid::now_v7(),
            accepted_by: Uuid::now_v7(),
            harvest_id: None,
            balance_after: -27_000_000,
            accepted_at,
        };

        assert!(acceptance.holds_at(accepted_at));
        assert!(acceptance.holds_at(accepted_at + TimeDelta::minutes(10)));
        assert!(!acceptance.holds_at(accepted_at + TimeDelta::seconds(601)));
    }
}
