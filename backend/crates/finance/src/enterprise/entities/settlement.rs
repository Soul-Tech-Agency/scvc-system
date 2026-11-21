use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::{non_negative, positive};
use crate::enterprise::value_objects::CashDirection;
use crate::enterprise::value_objects::rules::settlement_total_not_positive;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Settlement {
    id: Uuid,
    company_id: Uuid,
    title_id: Uuid,
    direction: CashDirection,
    installment_number: i16,
    account_id: Uuid,
    amount: i64,
    interest: i64,
    discount: i64,
    settled_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl Settlement {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        company_id: Uuid,
        title_id: Uuid,
        direction: CashDirection,
        installment_number: i16,
        account_id: Uuid,
        amount: i64,
        interest: i64,
        discount: i64,
        settled_on: NaiveDate,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Self::restore(
            Uuid::now_v7(),
            company_id,
            title_id,
            direction,
            installment_number,
            account_id,
            [amount, interest, discount],
            settled_on,
            now,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        title_id: Uuid,
        direction: CashDirection,
        installment_number: i16,
        account_id: Uuid,
        [amount, interest, discount]: [i64; 3],
        settled_on: NaiveDate,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        let settlement = Self {
            id,
            company_id,
            title_id,
            direction,
            installment_number,
            account_id,
            amount: positive("amount", amount)?,
            interest: non_negative("interest", interest)?,
            discount: non_negative("discount", discount)?,
            settled_on,
            created_at,
            deleted_at,
        };
        if settlement.total() <= 0 {
            return Err(settlement_total_not_positive());
        }
        Ok(settlement)
    }

    pub(crate) fn total(&self) -> i64 {
        self.amount + self.interest - self.discount
    }

    pub(crate) fn remove(&mut self, now: DateTime<Utc>) {
        self.deleted_at = Some(now);
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn title_id(&self) -> Uuid {
        self.title_id
    }

    pub(crate) fn direction(&self) -> CashDirection {
        self.direction
    }

    pub(crate) fn installment_number(&self) -> i16 {
        self.installment_number
    }

    pub(crate) fn account_id(&self) -> Uuid {
        self.account_id
    }

    pub(crate) fn amount(&self) -> i64 {
        self.amount
    }

    pub(crate) fn interest(&self) -> i64 {
        self.interest
    }

    pub(crate) fn discount(&self) -> i64 {
        self.discount
    }

    pub(crate) fn settled_on(&self) -> NaiveDate {
        self.settled_on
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

    fn settle(amount: i64, interest: i64, discount: i64) -> Result<Settlement, DomainError> {
        Settlement::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            CashDirection::Out,
            1,
            Uuid::now_v7(),
            amount,
            interest,
            discount,
            date("2026-02-01"),
            Utc::now(),
        )
    }

    #[test]
    fn totals_amount_plus_interest_minus_discount() {
        assert_eq!(settle(1000, 50, 20).map(|s| s.total()).ok(), Some(1030));
    }

    #[test]
    fn refuses_a_total_not_positive_and_negative_parts() {
        assert!(matches!(
            settle(100, 0, 100),
            Err(DomainError::Rule {
                code: "settlement_total_not_positive",
                ..
            })
        ));
        assert!(settle(0, 10, 0).is_err());
        assert!(settle(10, -1, 0).is_err());
        assert!(settle(10, 0, -1).is_err());
    }
}
