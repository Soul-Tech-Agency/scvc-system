use rust_decimal::Decimal;
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::weights::kilograms;

/// The producer's balance an outbound ticket left below zero when it was
/// posted (ADR 0013): the harvest it landed on (`None`: sem safra) and the
/// balance after the posting, in grams, always negative. It is the fact at
/// posting, never recomputed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegativeBalance {
    harvest_id: Option<Uuid>,
    grams: i64,
}

impl NegativeBalance {
    pub fn new(harvest_id: Option<Uuid>, grams: i64) -> Result<Self, DomainError> {
        if grams >= 0 {
            return Err(DomainError::Invalid {
                field: "negative_balance",
                message: "O saldo negativo deve ser menor que zero.".to_string(),
            });
        }
        Ok(Self { harvest_id, grams })
    }

    pub fn harvest_id(&self) -> Option<Uuid> {
        self.harvest_id
    }

    pub fn grams(&self) -> i64 {
        self.grams
    }

    pub fn kg(&self) -> Decimal {
        kilograms(self.grams)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_balance_below_zero_is_negative() {
        assert!(NegativeBalance::new(None, 0).is_err());
        assert!(NegativeBalance::new(None, 1).is_err());
        let balance = NegativeBalance::new(Some(Uuid::nil()), -2_540_500).unwrap();
        assert_eq!(balance.grams(), -2_540_500);
        assert_eq!(balance.kg().to_string(), "-2540.5");
        assert_eq!(balance.harvest_id(), Some(Uuid::nil()));
    }
}
