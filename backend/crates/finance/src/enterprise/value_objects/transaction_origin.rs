use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransactionOrigin {
    Manual(Uuid),
    Settlement(Uuid),
    Transfer(Uuid),
    /// ADR 0025: the `Out` in the account's company of a payment made by another company.
    Intercompany(Uuid),
    /// ADR 0053 D4: a side of the payment of a credit card's bill.
    CardBill(Uuid),
    /// ADR 0053 D8: the `In` on a credit card of an expense's refund.
    CardRefund(Uuid),
    /// FIN-S3: the `Out` that gives a customer's credit back to him. Written by the next version.
    CreditReturn(Uuid),
}

impl TransactionOrigin {
    pub fn new(
        kind: &str,
        origin_id: Option<Uuid>,
        category_id: Option<Uuid>,
    ) -> Result<Self, DomainError> {
        match (kind, origin_id, category_id) {
            ("manual", None, Some(category_id)) => Ok(TransactionOrigin::Manual(category_id)),
            ("settlement", Some(id), None) => Ok(TransactionOrigin::Settlement(id)),
            ("transfer", Some(id), None) => Ok(TransactionOrigin::Transfer(id)),
            ("intercompany", Some(id), None) => Ok(TransactionOrigin::Intercompany(id)),
            ("card_bill", Some(id), None) => Ok(TransactionOrigin::CardBill(id)),
            ("card_refund", Some(id), None) => Ok(TransactionOrigin::CardRefund(id)),
            ("credit_return", Some(id), None) => Ok(TransactionOrigin::CreditReturn(id)),
            _ => Err(DomainError::Invalid {
                field: "origin",
                message: "Origem do lançamento inválida.".to_string(),
            }),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            TransactionOrigin::Manual(_) => "manual",
            TransactionOrigin::Settlement(_) => "settlement",
            TransactionOrigin::Transfer(_) => "transfer",
            TransactionOrigin::Intercompany(_) => "intercompany",
            TransactionOrigin::CardBill(_) => "card_bill",
            TransactionOrigin::CardRefund(_) => "card_refund",
            TransactionOrigin::CreditReturn(_) => "credit_return",
        }
    }

    pub fn origin_id(&self) -> Option<Uuid> {
        match self {
            TransactionOrigin::Manual(_) => None,
            TransactionOrigin::Settlement(id)
            | TransactionOrigin::Transfer(id)
            | TransactionOrigin::Intercompany(id)
            | TransactionOrigin::CardBill(id)
            | TransactionOrigin::CardRefund(id)
            | TransactionOrigin::CreditReturn(id) => Some(*id),
        }
    }

    pub fn category_id(&self) -> Option<Uuid> {
        match self {
            TransactionOrigin::Manual(category_id) => Some(*category_id),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_origin_comes_back_from_its_columns() {
        let id = Uuid::now_v7();
        for origin in [
            TransactionOrigin::Manual(id),
            TransactionOrigin::Settlement(id),
            TransactionOrigin::Transfer(id),
            TransactionOrigin::Intercompany(id),
            TransactionOrigin::CardBill(id),
            TransactionOrigin::CardRefund(id),
            TransactionOrigin::CreditReturn(id),
        ] {
            assert_eq!(
                TransactionOrigin::new(origin.as_str(), origin.origin_id(), origin.category_id())
                    .unwrap(),
                origin
            );
        }
    }

    #[test]
    fn only_a_manual_transaction_has_a_category() {
        let id = Uuid::now_v7();

        assert!(TransactionOrigin::new("manual", None, None).is_err());
        assert!(TransactionOrigin::new("settlement", Some(id), Some(id)).is_err());
        assert!(TransactionOrigin::new("transfer", None, None).is_err());
        assert!(TransactionOrigin::new("other", Some(id), None).is_err());
    }
}
