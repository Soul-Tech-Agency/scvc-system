use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::{non_negative, optional_text, positive};
use crate::enterprise::value_objects::InputPurchaseStatus;
use crate::enterprise::value_objects::brasilia;
use crate::enterprise::value_objects::money::sum;

const MAX_ITEMS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InputPurchaseItem {
    product_id: Uuid,
    quantity: i64,
    cost: i64,
}

impl InputPurchaseItem {
    pub(crate) fn new(product_id: Uuid, quantity: i64, cost: i64) -> Result<Self, DomainError> {
        Ok(Self {
            product_id,
            quantity: positive("quantity", quantity)?,
            cost: non_negative("cost", cost)?,
        })
    }

    pub(crate) fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub(crate) fn quantity(&self) -> i64 {
        self.quantity
    }

    pub(crate) fn cost(&self) -> i64 {
        self.cost
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InputPurchaseDraft {
    pub(crate) supplier_id: Uuid,
    pub(crate) invoice_number: Option<String>,
    pub(crate) purchased_on: NaiveDate,
    pub(crate) category_id: Uuid,
    pub(crate) items: Vec<InputPurchaseItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InputPurchase {
    id: Uuid,
    company_id: Uuid,
    draft: InputPurchaseDraft,
    status: InputPurchaseStatus,
    created_at: DateTime<Utc>,
}

impl InputPurchase {
    pub(crate) fn new(
        company_id: Uuid,
        draft: InputPurchaseDraft,
        today: NaiveDate,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if draft.purchased_on > today {
            return Err(DomainError::invalid(
                "purchased_on",
                "A data da compra não pode estar no futuro.",
            ));
        }
        Self::restore(
            Uuid::now_v7(),
            company_id,
            draft,
            InputPurchaseStatus::Registered,
            now,
        )
    }

    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        draft: InputPurchaseDraft,
        status: InputPurchaseStatus,
        created_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if draft.items.is_empty() || draft.items.len() > MAX_ITEMS {
            return Err(DomainError::invalid("items", "Informe de 1 a 500 itens."));
        }
        let total = sum(draft.items.iter().map(InputPurchaseItem::cost))
            .ok_or_else(|| DomainError::invalid("items", "Valor grande demais."))?;
        if total <= 0 {
            return Err(DomainError::invalid(
                "items",
                "O total dos itens precisa ser maior que zero.",
            ));
        }
        let invoice_number = optional_text("invoice_number", draft.invoice_number.as_deref())?;
        Ok(Self {
            id,
            company_id,
            draft: InputPurchaseDraft {
                invoice_number,
                ..draft
            },
            status,
            created_at,
        })
    }

    pub(crate) fn total(&self) -> i64 {
        self.draft.items.iter().map(InputPurchaseItem::cost).sum()
    }

    pub(crate) fn description(&self) -> String {
        let date = brasilia::format(self.draft.purchased_on);
        match &self.draft.invoice_number {
            Some(number) => format!("Compra de insumos (NF {number}) em {date}"),
            None => format!("Compra de insumos em {date}"),
        }
    }

    pub(crate) fn undo(&mut self, keeps_title: bool) -> bool {
        if self.status != InputPurchaseStatus::Registered {
            return false;
        }
        self.status = if keeps_title {
            InputPurchaseStatus::Reverted
        } else {
            InputPurchaseStatus::Canceled
        };
        true
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn supplier_id(&self) -> Uuid {
        self.draft.supplier_id
    }

    pub(crate) fn invoice_number(&self) -> Option<&str> {
        self.draft.invoice_number.as_deref()
    }

    pub(crate) fn purchased_on(&self) -> NaiveDate {
        self.draft.purchased_on
    }

    pub(crate) fn category_id(&self) -> Uuid {
        self.draft.category_id
    }

    pub(crate) fn items(&self) -> &[InputPurchaseItem] {
        &self.draft.items
    }

    pub(crate) fn status(&self) -> InputPurchaseStatus {
        self.status
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::tests::date;

    fn draft(invoice_number: Option<&str>, costs: &[i64]) -> InputPurchaseDraft {
        InputPurchaseDraft {
            supplier_id: Uuid::now_v7(),
            invoice_number: invoice_number.map(str::to_string),
            purchased_on: date("2026-03-09"),
            category_id: Uuid::now_v7(),
            items: costs
                .iter()
                .map(|c| InputPurchaseItem::new(Uuid::now_v7(), 10, *c).unwrap())
                .collect(),
        }
    }

    #[test]
    fn totals_its_items_and_describes_its_payable() {
        let today = date("2026-03-10");
        let with_note = InputPurchase::new(
            Uuid::now_v7(),
            draft(Some(" 123 "), &[100, 0]),
            today,
            Utc::now(),
        )
        .unwrap();
        assert_eq!(with_note.total(), 100);
        assert_eq!(
            with_note.description(),
            "Compra de insumos (NF 123) em 09/03/2026"
        );
        let without =
            InputPurchase::new(Uuid::now_v7(), draft(Some(""), &[5]), today, Utc::now()).unwrap();
        assert_eq!(without.description(), "Compra de insumos em 09/03/2026");
    }

    #[test]
    fn refuses_no_items_a_zero_total_and_the_future() {
        let today = date("2026-03-10");
        assert!(InputPurchase::new(Uuid::now_v7(), draft(None, &[]), today, Utc::now()).is_err());
        assert!(InputPurchase::new(Uuid::now_v7(), draft(None, &[0]), today, Utc::now()).is_err());
        assert!(
            InputPurchase::new(
                Uuid::now_v7(),
                draft(None, &[1]),
                date("2026-03-08"),
                Utc::now()
            )
            .is_err()
        );
        assert!(InputPurchaseItem::new(Uuid::now_v7(), 0, 1).is_err());
    }

    #[test]
    fn undoing_happens_once() {
        let mut bought = InputPurchase::new(
            Uuid::now_v7(),
            draft(None, &[1]),
            date("2026-03-10"),
            Utc::now(),
        )
        .unwrap();
        assert!(bought.undo(false));
        assert_eq!(bought.status(), InputPurchaseStatus::Canceled);
        assert!(!bought.undo(true));
    }
}
