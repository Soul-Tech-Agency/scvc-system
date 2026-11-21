use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::positive;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BoardPrice {
    id: Uuid,
    company_id: Uuid,
    product_id: Uuid,
    effective_at: DateTime<Utc>,
    price_per_sack: i64,
    created_at: DateTime<Utc>,
}

impl BoardPrice {
    pub(crate) fn new(
        company_id: Uuid,
        product_id: Uuid,
        effective_at: Option<DateTime<Utc>>,
        price_per_sack: i64,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let effective_at = effective_at.unwrap_or(now);
        if effective_at > now {
            return Err(DomainError::invalid(
                "effective_at",
                "A lousa não pode valer a partir de um momento futuro.",
            ));
        }
        Self::restore(
            Uuid::now_v7(),
            company_id,
            product_id,
            effective_at,
            price_per_sack,
            now,
        )
    }

    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        product_id: Uuid,
        effective_at: DateTime<Utc>,
        price_per_sack: i64,
        created_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id,
            company_id,
            product_id,
            effective_at,
            price_per_sack: positive("price_per_sack", price_per_sack)?,
            created_at,
        })
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub(crate) fn effective_at(&self) -> DateTime<Utc> {
        self.effective_at
    }

    pub(crate) fn price_per_sack(&self) -> i64 {
        self.price_per_sack
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn defaults_to_now_and_refuses_the_future() {
        let now = Utc::now();
        let price = BoardPrice::new(Uuid::now_v7(), Uuid::now_v7(), None, 5900, now).unwrap();
        assert_eq!(price.effective_at(), now);
        assert!(
            BoardPrice::new(
                Uuid::now_v7(),
                Uuid::now_v7(),
                Some(now + Duration::minutes(1)),
                5900,
                now
            )
            .is_err()
        );
        assert!(BoardPrice::new(Uuid::now_v7(), Uuid::now_v7(), None, 0, now).is_err());
    }
}
