use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::title::planting_not_allowed;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::text::DESCRIPTION;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    id: Uuid,
    company_id: Uuid,
    account_id: Uuid,
    direction: CashDirection,
    amount: i64,
    occurred_on: NaiveDate,
    description: String,
    origin: TransactionOrigin,
    planting_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct TransactionDraft<'a> {
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub direction: CashDirection,
    pub amount: i64,
    pub occurred_on: NaiveDate,
    pub description: &'a str,
    pub origin: TransactionOrigin,
}

pub struct TransactionRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub direction: CashDirection,
    pub amount: i64,
    pub occurred_on: NaiveDate,
    pub description: String,
    pub origin: TransactionOrigin,
    pub planting_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn check_amount(amount: i64) -> Result<(), DomainError> {
    if amount <= 0 {
        return Err(DomainError::Invalid {
            field: "amount",
            message: "O valor deve ser maior que zero.".to_string(),
        });
    }
    Ok(())
}

impl Transaction {
    pub fn new(draft: TransactionDraft<'_>) -> Result<Self, DomainError> {
        check_amount(draft.amount)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            account_id: draft.account_id,
            direction: draft.direction,
            amount: draft.amount,
            occurred_on: draft.occurred_on,
            description: DESCRIPTION.required(draft.description)?,
            origin: draft.origin,
            planting_id: None,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: TransactionRecord) -> Result<Self, DomainError> {
        check_amount(record.amount)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            account_id: record.account_id,
            direction: record.direction,
            amount: record.amount,
            occurred_on: record.occurred_on,
            description: DESCRIPTION.required(&record.description)?,
            origin: record.origin,
            planting_id: record.planting_id,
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

    pub fn account_id(&self) -> Uuid {
        self.account_id
    }

    pub fn direction(&self) -> CashDirection {
        self.direction
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    #[cfg(test)]
    pub fn signed_amount(&self) -> i64 {
        self.amount * self.direction.sign()
    }

    pub fn occurred_on(&self) -> NaiveDate {
        self.occurred_on
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn origin(&self) -> TransactionOrigin {
        self.origin
    }

    pub fn planting_id(&self) -> Option<Uuid> {
        self.planting_id
    }

    pub fn plant(&mut self, planting_id: Option<Uuid>) -> Result<(), DomainError> {
        let manual = matches!(self.origin, TransactionOrigin::Manual(_));
        if planting_id.is_some() && (self.direction != CashDirection::Out || !manual) {
            return Err(planting_not_allowed());
        }
        self.planting_id = planting_id;
        Ok(())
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

    fn draft(amount: i64, description: &str) -> TransactionDraft<'_> {
        TransactionDraft {
            company_id: Uuid::now_v7(),
            account_id: Uuid::now_v7(),
            direction: CashDirection::Out,
            amount,
            occurred_on: "2026-03-10".parse().unwrap(),
            description,
            origin: TransactionOrigin::Manual(Uuid::now_v7()),
        }
    }

    #[test]
    fn a_transaction_has_a_positive_amount_and_a_description() {
        let transaction = Transaction::new(draft(15_000, " Conta de luz ")).unwrap();

        assert_eq!(transaction.description(), "Conta de luz");
        assert_eq!(transaction.signed_amount(), -15_000);
        assert!(matches!(
            Transaction::new(draft(0, "Luz")),
            Err(DomainError::Invalid {
                field: "amount",
                ..
            })
        ));
        assert!(matches!(
            Transaction::new(draft(1, "  ")),
            Err(DomainError::Invalid {
                field: "description",
                ..
            })
        ));
    }

    #[test]
    fn removing_keeps_the_first_time() {
        let mut transaction = Transaction::new(draft(1, "Luz")).unwrap();
        transaction.remove();
        let first = transaction.deleted_at();
        transaction.remove();

        assert!(transaction.is_removed());
        assert_eq!(transaction.deleted_at(), first);
    }

    #[test]
    fn only_a_manual_out_takes_a_planting() {
        let planting = Some(Uuid::now_v7());
        let mut out = Transaction::new(draft(1, "Pulverização")).unwrap();
        out.plant(planting).unwrap();
        assert_eq!(out.planting_id(), planting);

        let not_allowed = [
            TransactionDraft {
                direction: CashDirection::In,
                ..draft(1, "Venda")
            },
            TransactionDraft {
                origin: TransactionOrigin::Settlement(Uuid::now_v7()),
                ..draft(1, "Baixa")
            },
            TransactionDraft {
                origin: TransactionOrigin::Transfer(Uuid::now_v7()),
                ..draft(1, "Transferência")
            },
        ];
        for draft in not_allowed {
            let mut transaction = Transaction::new(draft).unwrap();
            assert!(matches!(
                transaction.plant(planting),
                Err(DomainError::Invalid {
                    field: "planting_id",
                    ..
                })
            ));
            transaction.plant(None).unwrap();
        }
    }
}
