use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::money::cents;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settlement {
    id: Uuid,
    company_id: Uuid,
    title_id: Uuid,
    installment_number: i16,
    account_id: Uuid,
    amount: i64,
    interest: i64,
    discount: i64,
    settled_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct SettlementDraft {
    pub company_id: Uuid,
    pub title_id: Uuid,
    pub installment_number: i16,
    pub account_id: Uuid,
    pub amount: i64,
    pub interest: i64,
    pub discount: i64,
    pub settled_on: NaiveDate,
}

pub struct SettlementRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub title_id: Uuid,
    pub installment_number: i16,
    pub account_id: Uuid,
    pub amount: i64,
    pub interest: i64,
    pub discount: i64,
    pub settled_on: NaiveDate,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn check(amount: i64, interest: i64, discount: i64) -> Result<(), DomainError> {
    if amount <= 0 {
        return Err(invalid("amount", "O valor deve ser maior que zero."));
    }
    if interest < 0 {
        return Err(invalid(
            "interest",
            "Os juros e a multa não podem ser negativos.",
        ));
    }
    if discount < 0 {
        return Err(invalid("discount", "O desconto não pode ser negativo."));
    }
    let net = cents(i128::from(amount) + i128::from(interest) - i128::from(discount))?;
    if net <= 0 {
        return Err(invalid(
            "discount",
            "O desconto não pode ser igual ou maior que o valor com juros.",
        ));
    }
    Ok(())
}

impl Settlement {
    pub fn new(draft: SettlementDraft) -> Result<Self, DomainError> {
        check(draft.amount, draft.interest, draft.discount)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            title_id: draft.title_id,
            installment_number: draft.installment_number,
            account_id: draft.account_id,
            amount: draft.amount,
            interest: draft.interest,
            discount: draft.discount,
            settled_on: draft.settled_on,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: SettlementRecord) -> Result<Self, DomainError> {
        check(record.amount, record.interest, record.discount)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            title_id: record.title_id,
            installment_number: record.installment_number,
            account_id: record.account_id,
            amount: record.amount,
            interest: record.interest,
            discount: record.discount,
            settled_on: record.settled_on,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn title_id(&self) -> Uuid {
        self.title_id
    }

    pub fn installment_number(&self) -> i16 {
        self.installment_number
    }

    pub fn account_id(&self) -> Uuid {
        self.account_id
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn interest(&self) -> i64 {
        self.interest
    }

    pub fn discount(&self) -> i64 {
        self.discount
    }

    pub fn net(&self) -> i64 {
        self.amount + self.interest - self.discount
    }

    pub fn settled_on(&self) -> NaiveDate {
        self.settled_on
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    #[cfg(test)]
    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(amount: i64, interest: i64, discount: i64) -> SettlementDraft {
        SettlementDraft {
            company_id: Uuid::now_v7(),
            title_id: Uuid::now_v7(),
            installment_number: 1,
            account_id: Uuid::now_v7(),
            amount,
            interest,
            discount,
            settled_on: "2026-03-10".parse().unwrap(),
        }
    }

    #[test]
    fn the_net_adds_the_interest_and_takes_the_discount() {
        let settlement = Settlement::new(draft(10_000, 250, 100)).unwrap();

        assert_eq!(settlement.net(), 10_150);
    }

    #[test]
    fn rejects_amounts_that_are_not_positive_and_negative_extras() {
        for (draft, field) in [
            (draft(0, 0, 0), "amount"),
            (draft(1, -1, 0), "interest"),
            (draft(1, 0, -1), "discount"),
            (draft(100, 0, 100), "discount"),
        ] {
            match Settlement::new(draft) {
                Err(DomainError::Invalid { field: got, .. }) => assert_eq!(got, field),
                other => panic!("expected invalid {field}, got {other:?}"),
            }
        }
    }
}
