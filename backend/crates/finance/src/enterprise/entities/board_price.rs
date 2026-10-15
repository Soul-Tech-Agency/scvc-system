use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardPrice {
    id: Uuid,
    company_id: Uuid,
    product_id: Uuid,
    effective_at: DateTime<Utc>,
    price_per_sack: i64,
    created_at: DateTime<Utc>,
}

pub struct BoardPriceRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub product_id: Uuid,
    pub effective_at: DateTime<Utc>,
    pub price_per_sack: i64,
    pub created_at: DateTime<Utc>,
}

fn check_price(price_per_sack: i64) -> Result<(), DomainError> {
    if price_per_sack <= 0 {
        return Err(DomainError::Invalid {
            field: "price_per_sack",
            message: "O preço por saca deve ser maior que zero.".to_string(),
        });
    }
    Ok(())
}

impl BoardPrice {
    pub fn new(
        company_id: Uuid,
        product_id: Uuid,
        effective_at: Option<DateTime<Utc>>,
        price_per_sack: i64,
    ) -> Result<Self, DomainError> {
        check_price(price_per_sack)?;
        let now = Utc::now();
        let effective_at = effective_at.unwrap_or(now);
        if effective_at > now {
            return Err(DomainError::Invalid {
                field: "effective_at",
                message: "A lousa não pode valer a partir de um momento futuro.".to_string(),
            });
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            product_id,
            effective_at,
            price_per_sack,
            created_at: now,
        })
    }

    pub fn restore(record: BoardPriceRecord) -> Result<Self, DomainError> {
        check_price(record.price_per_sack)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            product_id: record.product_id,
            effective_at: record.effective_at,
            price_per_sack: record.price_per_sack,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn effective_at(&self) -> DateTime<Utc> {
        self.effective_at
    }

    pub fn price_per_sack(&self) -> i64 {
        self.price_per_sack
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn takes_effect_now_by_default() {
        let before = Utc::now();
        let entry = BoardPrice::new(Uuid::now_v7(), Uuid::now_v7(), None, 12_000).unwrap();

        assert!(entry.effective_at() >= before && entry.effective_at() <= Utc::now());
    }

    #[test]
    fn can_take_effect_in_the_past_but_not_in_the_future() {
        let past = Utc::now() - Duration::hours(3);
        let entry = BoardPrice::new(Uuid::now_v7(), Uuid::now_v7(), Some(past), 12_000).unwrap();

        assert_eq!(entry.effective_at(), past);
        assert!(matches!(
            BoardPrice::new(
                Uuid::now_v7(),
                Uuid::now_v7(),
                Some(Utc::now() + Duration::minutes(5)),
                12_000
            ),
            Err(DomainError::Invalid {
                field: "effective_at",
                ..
            })
        ));
    }

    #[test]
    fn the_price_is_positive() {
        assert!(matches!(
            BoardPrice::new(Uuid::now_v7(), Uuid::now_v7(), None, 0),
            Err(DomainError::Invalid {
                field: "price_per_sack",
                ..
            })
        ));
    }
}
