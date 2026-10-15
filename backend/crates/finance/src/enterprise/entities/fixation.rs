use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::calendar::today;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fixation {
    id: Uuid,
    company_id: Uuid,
    contract_id: Uuid,
    quantity: i64,
    price_per_sack: i64,
    fixed_on: NaiveDate,
    created_at: DateTime<Utc>,
}

pub struct FixationRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub contract_id: Uuid,
    pub quantity: i64,
    pub price_per_sack: i64,
    pub fixed_on: NaiveDate,
    pub created_at: DateTime<Utc>,
}

fn check(quantity: i64, price_per_sack: i64) -> Result<(), DomainError> {
    if quantity <= 0 {
        return Err(DomainError::Invalid {
            field: "quantity",
            message: "A quantidade deve ser maior que zero.".to_string(),
        });
    }
    if price_per_sack <= 0 {
        return Err(DomainError::Invalid {
            field: "price_per_sack",
            message: "O preço por saca deve ser maior que zero.".to_string(),
        });
    }
    Ok(())
}

impl Fixation {
    pub fn new(
        company_id: Uuid,
        contract_id: Uuid,
        quantity: i64,
        price_per_sack: i64,
        fixed_on: NaiveDate,
    ) -> Result<Self, DomainError> {
        check(quantity, price_per_sack)?;
        if fixed_on > today() {
            return Err(DomainError::Invalid {
                field: "fixed_on",
                message: "A data da fixação não pode estar no futuro.".to_string(),
            });
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            contract_id,
            quantity,
            price_per_sack,
            fixed_on,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: FixationRecord) -> Result<Self, DomainError> {
        check(record.quantity, record.price_per_sack)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            contract_id: record.contract_id,
            quantity: record.quantity,
            price_per_sack: record.price_per_sack,
            fixed_on: record.fixed_on,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn contract_id(&self) -> Uuid {
        self.contract_id
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn price_per_sack(&self) -> i64 {
        self.price_per_sack
    }

    pub fn fixed_on(&self) -> NaiveDate {
        self.fixed_on
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
mod tests {
    use chrono::Days;

    use super::*;

    #[test]
    fn a_fixation_has_a_positive_quantity_and_price() {
        let fixation = Fixation::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            60_000_000,
            13_000,
            "2026-03-10".parse().unwrap(),
        )
        .unwrap();

        assert_eq!(fixation.quantity(), 60_000_000);
        for (quantity, price, field) in [(0, 1, "quantity"), (1, 0, "price_per_sack")] {
            match Fixation::new(
                Uuid::now_v7(),
                Uuid::now_v7(),
                quantity,
                price,
                "2026-03-10".parse().unwrap(),
            ) {
                Err(DomainError::Invalid { field: got, .. }) => assert_eq!(got, field),
                other => panic!("expected invalid {field}, got {other:?}"),
            }
        }
    }

    #[test]
    fn a_fixation_is_not_in_the_future() {
        let tomorrow = today().checked_add_days(Days::new(1)).unwrap();

        assert!(matches!(
            Fixation::new(Uuid::now_v7(), Uuid::now_v7(), 1, 1, tomorrow),
            Err(DomainError::Invalid {
                field: "fixed_on",
                ..
            })
        ));
        assert!(Fixation::new(Uuid::now_v7(), Uuid::now_v7(), 1, 1, today()).is_ok());
    }
}
