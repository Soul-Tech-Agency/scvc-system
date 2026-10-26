use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    quote_id: Option<Uuid>,
    store_name: String,
    amount: i64,
    reason: Option<String>,
    chosen_by: Option<Uuid>,
    chosen_at: DateTime<Utc>,
}

impl Choice {
    pub fn new(
        quote_id: Option<Uuid>,
        store_name: String,
        amount: i64,
        reason: Option<String>,
        chosen_by: Option<Uuid>,
        chosen_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if amount <= 0 {
            return Err(DomainError::Invalid {
                field: "amount",
                message: "Informe o valor da compra.".to_string(),
            });
        }
        Ok(Self {
            quote_id,
            store_name,
            amount,
            reason,
            chosen_by,
            chosen_at,
        })
    }

    pub fn quote_id(&self) -> Option<Uuid> {
        self.quote_id
    }

    pub fn store_name(&self) -> &str {
        &self.store_name
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    pub fn chosen_by(&self) -> Option<Uuid> {
        self.chosen_by
    }

    pub fn chosen_at(&self) -> DateTime<Utc> {
        self.chosen_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amount_of_zero_is_invalid() {
        assert!(matches!(
            Choice::new(None, "Loja A".to_string(), 0, None, None, Utc::now()),
            Err(DomainError::Invalid {
                field: "amount",
                ..
            })
        ));
    }
}
