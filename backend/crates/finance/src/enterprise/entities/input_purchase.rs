use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::input_delivery::InputUndo;
use crate::enterprise::entities::purchase::PurchaseNote;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
use crate::enterprise::value_objects::money::cents;
use crate::enterprise::value_objects::text::INVOICE_NUMBER;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputPurchaseItem {
    product_id: Uuid,
    quantity: i64,
    cost: i64,
    package_grams: Option<i64>,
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
            package_grams: None,
        })
    }

    pub fn in_packages_of(self, package_grams: Option<i64>) -> Self {
        Self {
            package_grams,
            ..self
        }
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

    /// What each package weighed on the day of the purchase; the quantity never depends on it.
    pub fn package_grams(&self) -> Option<i64> {
        self.package_grams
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
    freight_value: Option<i64>,
    freight_id: Option<Uuid>,
    awaits_delivery: bool,
    undone: Option<InputUndo>,
    fiscal_note: Option<PurchaseNote>,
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
    pub freight_value: Option<i64>,
    pub freight_id: Option<Uuid>,
    pub awaits_delivery: bool,
    pub undone: Option<InputUndo>,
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
            freight_value: None,
            freight_id: None,
            awaits_delivery: false,
            undone: None,
            fiscal_note: None,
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
            freight_value: record.freight_value,
            freight_id: record.freight_id,
            awaits_delivery: record.awaits_delivery,
            undone: record.undone,
            fiscal_note: None,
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

    /// The received note it was opened from, never one linked to it by hand.
    pub fn fiscal_note(&self) -> Option<&PurchaseNote> {
        self.fiscal_note.as_ref()
    }

    pub fn with_fiscal_note(mut self, note: Option<PurchaseNote>) -> Self {
        self.fiscal_note = note;
        self
    }

    pub fn keep_packages(&mut self, package_of: impl Fn(Uuid) -> Option<i64>) {
        for item in &mut self.items {
            *item = item.in_packages_of(package_of(item.product_id));
        }
    }

    /// The freight of the purchase, in the supplier's own nota until `link_freight`.
    pub fn add_freight(&mut self, value: i64) -> Result<(), DomainError> {
        if value <= 0 {
            return Err(DomainError::Invalid {
                field: "freight.value",
                message: "O valor do frete deve ser maior que zero.".to_string(),
            });
        }
        cents(i128::from(self.items_total()) + i128::from(value))?;
        self.freight_value = Some(value);
        Ok(())
    }

    /// The freight is paid to a carrier, apart from the supplier.
    pub fn link_freight(&mut self, freight_id: Uuid) {
        self.freight_id = Some(freight_id);
    }

    pub fn freight_value(&self) -> Option<i64> {
        self.freight_value
    }

    pub fn freight_id(&self) -> Option<Uuid> {
        self.freight_id
    }

    /// The goods enter the stock at the delivery; `false` when they entered at the register.
    pub fn awaits_delivery(&self) -> bool {
        self.awaits_delivery
    }

    pub fn wait_for_delivery(&mut self) {
        self.awaits_delivery = true;
    }

    /// Who undid the purchase here, and why; one undone by the stock has only its `status`.
    pub fn undone(&self) -> Option<&InputUndo> {
        self.undone.as_ref()
    }

    pub fn record_undo(&mut self, undone: InputUndo) {
        self.undone = Some(undone);
    }

    pub fn hide_undo_reason(&mut self) {
        if let Some(undone) = &mut self.undone {
            undone.reason = None;
        }
    }

    #[cfg(test)]
    pub fn forget_undo_reason(&mut self) {
        if let Some(reason) = self
            .undone
            .as_mut()
            .and_then(|undone| undone.reason.as_mut())
        {
            *reason = super::offset::FORGOTTEN_REASON.to_string();
        }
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

    fn items_total(&self) -> i64 {
        self.items.iter().map(InputPurchaseItem::cost).sum()
    }

    /// What the supplier is paid: the items and the freight of the same nota.
    pub fn total(&self) -> i64 {
        let in_the_nota = self.freight_value.filter(|_| self.freight_id.is_none());
        self.items_total() + in_the_nota.unwrap_or_default()
    }

    /// What each item enters the stock with: its cost and its share of the freight, by value. The
    /// cents left by the rounding go to the largest item.
    pub fn stock_costs(&self) -> Vec<i64> {
        let freight = self.freight_value.unwrap_or_default();
        let total = i128::from(self.items_total());
        let mut costs: Vec<i64> = self
            .items
            .iter()
            .map(|item| {
                let share = i128::from(freight) * i128::from(item.cost) / total;
                item.cost + i64::try_from(share).unwrap_or_default()
            })
            .collect();
        let left = self.items_total() + freight - costs.iter().sum::<i64>();
        let largest = (0..self.items.len())
            .rev()
            .max_by_key(|&line| self.items[line].cost);
        if let Some(line) = largest {
            costs[line] += left;
        }
        costs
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

    fn with_costs(costs: &[i64], freight: i64) -> InputPurchase {
        let items = costs
            .iter()
            .map(|cost| InputPurchaseItem::new(Uuid::now_v7(), 1, *cost).unwrap())
            .collect();
        let mut purchase = InputPurchase::new(draft(items, today())).unwrap();
        purchase.add_freight(freight).unwrap();
        purchase
    }

    #[test]
    fn the_freight_is_shared_by_value_and_adds_up_exactly() {
        for (costs, freight, expected) in [
            (vec![600_000, 400_000], 100_000, vec![660_000, 440_000]),
            (vec![100, 101, 100], 100, vec![133, 135, 133]),
            (vec![100, 100, 100], 100, vec![134, 133, 133]),
            (vec![0, 500], 1, vec![0, 501]),
        ] {
            let purchase = with_costs(&costs, freight);

            assert_eq!(purchase.stock_costs(), expected);
            assert_eq!(
                purchase.stock_costs().iter().sum::<i64>(),
                costs.iter().sum::<i64>() + freight
            );
        }
    }

    #[test]
    fn only_the_freight_of_the_same_nota_is_paid_to_the_supplier() {
        let mut purchase = with_costs(&[600_000, 400_000], 100_000);
        assert_eq!(purchase.total(), 1_100_000);

        purchase.link_freight(Uuid::now_v7());

        assert_eq!(purchase.total(), 1_000_000);
        assert_eq!(purchase.stock_costs(), [660_000, 440_000]);
    }

    #[test]
    fn a_freight_is_above_zero_and_a_purchase_without_one_keeps_its_costs() {
        let mut purchase = InputPurchase::new(draft(
            vec![InputPurchaseItem::new(Uuid::now_v7(), 1, 700).unwrap()],
            today(),
        ))
        .unwrap();

        for value in [0, -1] {
            assert!(matches!(
                purchase.add_freight(value),
                Err(DomainError::Invalid {
                    field: "freight.value",
                    ..
                })
            ));
        }
        assert_eq!(purchase.stock_costs(), [700]);
        assert_eq!(purchase.total(), 700);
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
