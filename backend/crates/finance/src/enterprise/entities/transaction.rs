use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::{positive, required_text};
use crate::enterprise::value_objects::{CashDirection, TransactionOrigin};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TransactionDraft {
    pub(crate) account_id: Uuid,
    pub(crate) direction: CashDirection,
    pub(crate) amount: i64,
    pub(crate) occurred_on: NaiveDate,
    pub(crate) description: String,
    pub(crate) origin: TransactionOrigin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Transaction {
    id: Uuid,
    company_id: Uuid,
    account_id: Uuid,
    direction: CashDirection,
    amount: i64,
    occurred_on: NaiveDate,
    description: String,
    origin: TransactionOrigin,
    title_category_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl Transaction {
    pub(crate) fn new(
        company_id: Uuid,
        draft: TransactionDraft,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Self::restore(Uuid::now_v7(), company_id, draft, now, None)
    }

    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        draft: TransactionDraft,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id,
            company_id,
            account_id: draft.account_id,
            direction: draft.direction,
            amount: positive("amount", draft.amount)?,
            occurred_on: draft.occurred_on,
            description: required_text("description", &draft.description)?,
            origin: draft.origin,
            title_category_id: None,
            created_at,
            deleted_at,
        })
    }

    pub(crate) fn with_title_category(mut self, category_id: Option<Uuid>) -> Self {
        if matches!(self.origin, TransactionOrigin::Settlement(_)) {
            self.title_category_id = category_id;
        }
        self
    }

    pub(crate) fn category_id(&self) -> Option<Uuid> {
        self.origin.category_id().or(self.title_category_id)
    }

    pub(crate) fn remove(&mut self, now: DateTime<Utc>) {
        self.deleted_at = Some(now);
    }

    #[cfg(test)]
    pub(crate) fn signed_amount(&self) -> i64 {
        self.direction.signed(self.amount)
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn account_id(&self) -> Uuid {
        self.account_id
    }

    pub(crate) fn direction(&self) -> CashDirection {
        self.direction
    }

    pub(crate) fn amount(&self) -> i64 {
        self.amount
    }

    pub(crate) fn occurred_on(&self) -> NaiveDate {
        self.occurred_on
    }

    pub(crate) fn description(&self) -> &str {
        &self.description
    }

    pub(crate) fn origin(&self) -> TransactionOrigin {
        self.origin
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::tests::date;

    #[test]
    fn needs_a_positive_amount_and_a_description() {
        let draft = |amount, description: &str| TransactionDraft {
            account_id: Uuid::now_v7(),
            direction: CashDirection::Out,
            amount,
            occurred_on: date("2026-02-01"),
            description: description.into(),
            origin: TransactionOrigin::Manual(Uuid::now_v7()),
        };
        let ok = Transaction::new(Uuid::now_v7(), draft(100, "Energia"), Utc::now()).unwrap();
        assert_eq!(ok.signed_amount(), -100);
        assert!(Transaction::new(Uuid::now_v7(), draft(0, "Energia"), Utc::now()).is_err());
        assert!(Transaction::new(Uuid::now_v7(), draft(1, " "), Utc::now()).is_err());
    }
}
