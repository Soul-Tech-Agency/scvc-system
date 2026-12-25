use std::str::FromStr;

use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExpenseOrigin {
    InputPurchase,
    Title,
}

impl ExpenseOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InputPurchase => "input_purchase",
            Self::Title => "title",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::InputPurchase => "Compra de insumos",
            Self::Title => "Conta a pagar",
        }
    }
}

impl FromStr for ExpenseOrigin {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "input_purchase" => Ok(Self::InputPurchase),
            "title" => Ok(Self::Title),
            _ => Err(DomainError::Invalid {
                field: "origin",
                message: "Origem da despesa inválida.".to_string(),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpenseLink {
    origin: ExpenseOrigin,
    origin_id: Uuid,
    amount: i64,
    recorded: bool,
    changed_at: DateTime<Utc>,
}

impl ExpenseLink {
    pub fn new(
        origin: ExpenseOrigin,
        origin_id: Uuid,
        amount: i64,
        recorded: bool,
        changed_at: DateTime<Utc>,
    ) -> Self {
        Self {
            origin,
            origin_id,
            amount,
            recorded,
            changed_at,
        }
    }

    pub fn origin(&self) -> ExpenseOrigin {
        self.origin
    }

    pub fn origin_id(&self) -> Uuid {
        self.origin_id
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn recorded(&self) -> bool {
        self.recorded
    }

    pub fn changed_at(&self) -> DateTime<Utc> {
        self.changed_at
    }

    pub fn replaces(&self, stored: &ExpenseLink) -> bool {
        if self.changed_at <= stored.changed_at {
            return false;
        }
        self.origin_id == stored.origin_id || self.recorded
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    fn link(origin_id: Uuid, recorded: bool, changed_at: DateTime<Utc>) -> ExpenseLink {
        ExpenseLink::new(
            ExpenseOrigin::Title,
            origin_id,
            41_000,
            recorded,
            changed_at,
        )
    }

    #[test]
    fn a_newer_event_about_the_same_expense_wins() {
        let now = Utc::now();
        let expense = Uuid::now_v7();

        assert!(link(expense, false, now).replaces(&link(
            expense,
            true,
            now - Duration::seconds(1)
        )));
        assert!(
            !link(expense, true, now - Duration::seconds(1)).replaces(&link(expense, false, now))
        );
    }

    #[test]
    fn another_expense_replaces_only_when_it_records_and_is_newer() {
        let now = Utc::now();
        let stored = link(Uuid::now_v7(), false, now - Duration::seconds(5));

        assert!(link(Uuid::now_v7(), true, now).replaces(&stored));
        assert!(!link(Uuid::now_v7(), false, now).replaces(&stored));
        assert!(!link(Uuid::now_v7(), true, now - Duration::seconds(10)).replaces(&stored));
    }

    #[test]
    fn the_origin_round_trips_through_its_stored_value() {
        for origin in [ExpenseOrigin::InputPurchase, ExpenseOrigin::Title] {
            assert_eq!(origin.as_str().parse::<ExpenseOrigin>().unwrap(), origin);
        }
        assert!("sale".parse::<ExpenseOrigin>().is_err());
    }
}
