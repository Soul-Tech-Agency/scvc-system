use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::capped_money;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareholderReferencePrice {
    id: Uuid,
    company_id: Uuid,
    partner_id: Uuid,
    product_id: Uuid,
    price_per_sack: i64,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

pub struct ShareholderReferencePriceRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub partner_id: Uuid,
    pub product_id: Uuid,
    pub price_per_sack: i64,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

fn check_price(price_per_sack: i64) -> Result<i64, DomainError> {
    if price_per_sack <= 0 {
        return Err(DomainError::Invalid {
            field: "price_per_sack",
            message: "O preço por saca deve ser maior que zero.".to_string(),
        });
    }
    capped_money("price_per_sack", price_per_sack)
}

impl ShareholderReferencePrice {
    pub fn new(
        company_id: Uuid,
        partner_id: Uuid,
        product_id: Uuid,
        price_per_sack: i64,
        created_by: Uuid,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            partner_id,
            product_id,
            price_per_sack: check_price(price_per_sack)?,
            created_by,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: ShareholderReferencePriceRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            partner_id: record.partner_id,
            product_id: record.product_id,
            price_per_sack: check_price(record.price_per_sack)?,
            created_by: record.created_by,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn partner_id(&self) -> Uuid {
        self.partner_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn price_per_sack(&self) -> i64 {
        self.price_per_sack
    }

    pub fn created_by(&self) -> Uuid {
        self.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn price(price_per_sack: i64) -> Result<ShareholderReferencePrice, DomainError> {
        ShareholderReferencePrice::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            price_per_sack,
            Uuid::now_v7(),
        )
    }

    fn invalid_price(result: Result<ShareholderReferencePrice, DomainError>) -> bool {
        matches!(
            result,
            Err(DomainError::Invalid {
                field: "price_per_sack",
                ..
            })
        )
    }

    #[test]
    fn keeps_the_typed_price_with_who_set_it() {
        let created_by = Uuid::now_v7();
        let stored = ShareholderReferencePrice::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            6_000,
            created_by,
        )
        .unwrap();

        assert_eq!(stored.price_per_sack(), 6_000);
        assert_eq!(stored.created_by(), created_by);
    }

    #[test]
    fn rejects_a_price_of_zero_or_below() {
        assert!(invalid_price(price(0)));
        assert!(invalid_price(price(-1)));
    }

    #[test]
    fn rejects_a_price_above_the_money_cap() {
        assert!(price(10_000_000_000_000).is_ok());
        assert!(invalid_price(price(10_000_000_000_001)));
    }
}
