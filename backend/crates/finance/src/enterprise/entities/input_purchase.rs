use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
use crate::enterprise::value_objects::money::cents;
use crate::enterprise::value_objects::text::INVOICE_NUMBER;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputPurchaseItem {
    product_id: Uuid,
    quantity: i64,
    cost: i64,
}

impl InputPurchaseItem {
    pub fn new(product_id: Uuid, quantity: i64, cost: i64) -> Result<Self, DomainError> {
        if quantity <= 0 {
            return Err(DomainError::Invalid {
                field: "items",
                message: "A quantidade de cada item deve ser maior que zero.".to_string(),
            });
        }
        if cost < 0 {
            return Err(DomainError::Invalid {
                field: "items",
                message: "O custo de um item não pode ser negativo.".to_string(),
            });
        }
        Ok(Self {
            product_id,
            quantity,
            cost,
        })
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn cost(&self) -> i64 {
        self.cost
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputPurchase {
    id: Uuid,
    company_id: Uuid,
    supplier_id: Uuid,
    invoice_number: Option<String>,
    purchased_on: NaiveDate,
    category_id: Uuid,
    items: Vec<InputPurchaseItem>,
    status: InputPurchaseStatus,
    purchase_request_id: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
}

pub struct InputPurchaseDraft<'a> {
    pub company_id: Uuid,
    pub supplier_id: Uuid,
    pub invoice_number: Option<&'a str>,
    pub purchased_on: NaiveDate,
    pub category_id: Uuid,
    pub items: Vec<InputPurchaseItem>,
}

pub struct InputPurchaseRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub supplier_id: Uuid,
    pub invoice_number: Option<String>,
    pub purchased_on: NaiveDate,
    pub category_id: Uuid,
    pub items: Vec<InputPurchaseItem>,
    pub status: InputPurchaseStatus,
    pub purchase_request_id: Option<Uuid>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
}

fn check_items(items: &[InputPurchaseItem]) -> Result<i64, DomainError> {
    if items.is_empty() {
        return Err(DomainError::Invalid {
            field: "items",
            message: "Informe ao menos um item.".to_string(),
        });
    }
    let total = cents(items.iter().map(|item| i128::from(item.cost)).sum())?;
    if total <= 0 {
        return Err(DomainError::Invalid {
            field: "items",
            message: "O total da compra deve ser maior que zero.".to_string(),
        });
    }
    Ok(total)
}

impl InputPurchase {
    pub fn new(draft: InputPurchaseDraft<'_>) -> Result<Self, DomainError> {
        check_items(&draft.items)?;
        if draft.purchased_on > today() {
            return Err(DomainError::Invalid {
                field: "purchased_on",
                message: "A data da compra não pode estar no futuro.".to_string(),
            });
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            supplier_id: draft.supplier_id,
            invoice_number: INVOICE_NUMBER.optional(draft.invoice_number)?,
            purchased_on: draft.purchased_on,
            category_id: draft.category_id,
            items: draft.items,
            status: InputPurchaseStatus::Registered,
            purchase_request_id: None,
            version: 0,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: InputPurchaseRecord) -> Result<Self, DomainError> {
        check_items(&record.items)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            supplier_id: record.supplier_id,
            invoice_number: INVOICE_NUMBER.optional(record.invoice_number.as_deref())?,
            purchased_on: record.purchased_on,
            category_id: record.category_id,
            items: record.items,
            status: record.status,
            purchase_request_id: record.purchase_request_id,
            version: record.version,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn supplier_id(&self) -> Uuid {
        self.supplier_id
    }

    pub fn invoice_number(&self) -> Option<&str> {
        self.invoice_number.as_deref()
    }

    pub fn purchased_on(&self) -> NaiveDate {
        self.purchased_on
    }

    pub fn category_id(&self) -> Uuid {
        self.category_id
    }

    pub fn items(&self) -> &[InputPurchaseItem] {
        &self.items
    }

    pub fn status(&self) -> InputPurchaseStatus {
        self.status
    }

    pub fn purchase_request_id(&self) -> Option<Uuid> {
        self.purchase_request_id
    }

    pub fn name_purchase_request(&mut self, purchase_request_id: Option<Uuid>) {
        self.purchase_request_id = purchase_request_id;
    }

    #[cfg(test)]
    pub fn is_live_expense_of(&self, company_id: Uuid, purchase_request_id: Uuid) -> bool {
        self.company_id == company_id
            && self.purchase_request_id == Some(purchase_request_id)
            && self.status != InputPurchaseStatus::Canceled
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    #[cfg(test)]
    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn total(&self) -> i64 {
        self.items.iter().map(InputPurchaseItem::cost).sum()
    }

    pub fn is_undone(&self) -> bool {
        self.status != InputPurchaseStatus::Registered
    }

    pub fn undo(&mut self, title_kept: bool) {
        self.status = if title_kept {
            InputPurchaseStatus::Reverted
        } else {
            InputPurchaseStatus::Canceled
        };
    }
}

#[cfg(test)]
mod tests {
    use chrono::Days;

    use super::*;

    fn draft(
        items: Vec<InputPurchaseItem>,
        purchased_on: NaiveDate,
    ) -> InputPurchaseDraft<'static> {
        InputPurchaseDraft {
            company_id: Uuid::now_v7(),
            supplier_id: Uuid::now_v7(),
            invoice_number: Some(" 12345 "),
            purchased_on,
            category_id: Uuid::now_v7(),
            items,
        }
    }

    #[test]
    fn the_total_is_the_sum_of_the_items() {
        let purchase = InputPurchase::new(draft(
            vec![
                InputPurchaseItem::new(Uuid::now_v7(), 2_000_000, 1_200_000).unwrap(),
                InputPurchaseItem::new(Uuid::now_v7(), 10, 0).unwrap(),
            ],
            today(),
        ))
        .unwrap();

        assert_eq!(purchase.total(), 1_200_000);
        assert_eq!(purchase.invoice_number(), Some("12345"));
        assert_eq!(purchase.status(), InputPurchaseStatus::Registered);
    }

    #[test]
    fn needs_items_with_a_positive_total() {
        assert!(InputPurchase::new(draft(vec![], today())).is_err());
        assert!(
            InputPurchase::new(draft(
                vec![InputPurchaseItem::new(Uuid::now_v7(), 1, 0).unwrap()],
                today()
            ))
            .is_err()
        );
        assert!(InputPurchaseItem::new(Uuid::now_v7(), 0, 1).is_err());
        assert!(InputPurchaseItem::new(Uuid::now_v7(), 1, -1).is_err());
    }

    #[test]
    fn is_not_in_the_future() {
        let tomorrow = today().checked_add_days(Days::new(1)).unwrap();

        assert!(matches!(
            InputPurchase::new(draft(
                vec![InputPurchaseItem::new(Uuid::now_v7(), 1, 1).unwrap()],
                tomorrow
            )),
            Err(DomainError::Invalid {
                field: "purchased_on",
                ..
            })
        ));
    }
}
