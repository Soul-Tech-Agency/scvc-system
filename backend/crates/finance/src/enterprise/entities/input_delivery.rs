use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;

/// Who undid a purchase or a receipt, or reopened a closing, and why. An integration key leaves
/// no person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputUndo {
    pub at: DateTime<Utc>,
    pub by: Option<Uuid>,
    pub reason: Option<String>,
}

/// `line` is the item's place in the purchase, from 1; `quantity` includes the `excess`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputReceiptItem {
    pub line: i16,
    pub quantity: i64,
    pub excess: i64,
    pub cost: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputReceipt {
    pub id: Uuid,
    pub received_on: NaiveDate,
    pub received_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub excess_reason: Option<String>,
    pub items: Vec<InputReceiptItem>,
    pub undone: Option<InputUndo>,
}

/// What of a line will not come. `reason` is `None` only for who may not read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputPurchaseClosing {
    pub id: Uuid,
    pub line: i16,
    pub quantity: i64,
    pub cost: i64,
    pub reason: Option<String>,
    pub closed_by: Uuid,
    pub closed_at: DateTime<Utc>,
    pub reopened: Option<InputUndo>,
}

/// What came of a purchase, the undone receipts and the reopened closings included.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Deliveries {
    pub receipts: Vec<InputReceipt>,
    pub closings: Vec<InputPurchaseClosing>,
}

impl Deliveries {
    pub fn hide_reasons(&mut self) {
        for receipt in &mut self.receipts {
            receipt.excess_reason = None;
            if let Some(undone) = &mut receipt.undone {
                undone.reason = None;
            }
        }
        for closing in &mut self.closings {
            closing.reason = None;
            if let Some(reopened) = &mut closing.reopened {
                reopened.reason = None;
            }
        }
    }

    #[cfg(test)]
    pub fn forget_reasons(&mut self) {
        let receipts = self.receipts.iter_mut().flat_map(|receipt| {
            let undone = receipt.undone.as_mut().map(|undone| &mut undone.reason);
            std::iter::once(&mut receipt.excess_reason).chain(undone)
        });
        let closings = self.closings.iter_mut().flat_map(|closing| {
            let reopened = closing.reopened.as_mut().map(|undone| &mut undone.reason);
            std::iter::once(&mut closing.reason).chain(reopened)
        });
        for reason in receipts.chain(closings).flatten() {
            *reason = super::offset::FORGOTTEN_REASON.to_string();
        }
    }

    pub fn people(&self) -> impl Iterator<Item = Uuid> + '_ {
        let received = self.receipts.iter().flat_map(|receipt| {
            std::iter::once(receipt.received_by)
                .chain(receipt.undone.as_ref().and_then(|undone| undone.by))
        });
        let closed = self.closings.iter().flat_map(|closing| {
            std::iter::once(closing.closed_by)
                .chain(closing.reopened.as_ref().and_then(|undone| undone.by))
        });
        received.chain(closed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputDelivery {
    Awaiting,
    Partial,
    Received,
    ReceivedWithDifference,
    NotReceived,
}

impl InputDelivery {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Awaiting => "awaiting",
            Self::Partial => "partial",
            Self::Received => "received",
            Self::ReceivedWithDifference => "received_with_difference",
            Self::NotReceived => "not_received",
        }
    }
}

/// `received` includes the `excess`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeliveredLine {
    pub received: i64,
    pub excess: i64,
    pub closed: i64,
    pub missing: i64,
    pub missing_cost: i64,
}

/// `delivery` is `None`, with nothing missing, for a purchase that doesn't stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivered {
    pub delivery: Option<InputDelivery>,
    pub lines: Vec<DeliveredLine>,
}

impl Delivered {
    pub fn of(purchase: &InputPurchase, deliveries: &Deliveries) -> Self {
        let stands =
            purchase.status() == InputPurchaseStatus::Registered && purchase.undone().is_none();
        if !purchase.awaits_delivery() {
            return Self {
                delivery: stands.then_some(InputDelivery::Received),
                lines: purchase
                    .items()
                    .iter()
                    .map(|item| DeliveredLine {
                        received: item.quantity(),
                        ..DeliveredLine::default()
                    })
                    .collect(),
            };
        }
        let mut delivered: HashMap<i16, (DeliveredLine, i64)> = HashMap::new();
        for item in deliveries
            .receipts
            .iter()
            .filter(|receipt| receipt.undone.is_none())
            .flat_map(|receipt| &receipt.items)
        {
            let (line, cost) = delivered.entry(item.line).or_default();
            line.received += item.quantity;
            line.excess += item.excess;
            *cost += item.cost;
        }
        for closing in deliveries
            .closings
            .iter()
            .filter(|closing| closing.reopened.is_none())
        {
            let (line, cost) = delivered.entry(closing.line).or_default();
            line.closed += closing.quantity;
            *cost += closing.cost;
        }
        let lines: Vec<DeliveredLine> = (1_i16..)
            .zip(purchase.items().iter().zip(purchase.stock_costs()))
            .map(|(number, (item, stock_cost))| {
                let (mut line, cost) = delivered.remove(&number).unwrap_or_default();
                if stands {
                    let settled = line.received - line.excess + line.closed;
                    line.missing = (item.quantity() - settled).max(0);
                    line.missing_cost = (stock_cost - cost).max(0);
                }
                line
            })
            .collect();
        let missing = lines.iter().any(|line| line.missing > 0);
        let received = lines.iter().any(|line| line.received > 0);
        let differs = lines.iter().any(|line| line.excess > 0 || line.closed > 0);
        let delivery = match (missing, received) {
            (true, false) => InputDelivery::Awaiting,
            (true, true) => InputDelivery::Partial,
            (false, false) => InputDelivery::NotReceived,
            (false, true) if differs => InputDelivery::ReceivedWithDifference,
            (false, true) => InputDelivery::Received,
        };
        Self {
            delivery: stands.then_some(delivery),
            lines,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::input_purchase::{InputPurchaseItem, InputPurchaseRecord};

    fn waiting(items: &[(i64, i64)]) -> InputPurchaseRecord {
        InputPurchaseRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            supplier_id: Uuid::now_v7(),
            invoice_number: None,
            purchased_on: NaiveDate::from_ymd_opt(2026, 3, 10).unwrap(),
            category_id: Uuid::now_v7(),
            items: items
                .iter()
                .map(|&(quantity, cost)| {
                    InputPurchaseItem::new(Uuid::now_v7(), quantity, cost).unwrap()
                })
                .collect(),
            status: InputPurchaseStatus::Registered,
            purchase_request_id: None,
            freight_value: None,
            freight_id: None,
            awaits_delivery: true,
            undone: None,
            version: 0,
            created_at: Utc::now(),
        }
    }

    fn undo() -> InputUndo {
        InputUndo {
            at: Utc::now(),
            by: Some(Uuid::now_v7()),
            reason: Some("Lançado errado".to_string()),
        }
    }

    fn receipt(line: i16, quantity: i64, excess: i64, cost: i64) -> InputReceipt {
        InputReceipt {
            id: Uuid::now_v7(),
            received_on: NaiveDate::from_ymd_opt(2026, 3, 12).unwrap(),
            received_by: Uuid::now_v7(),
            created_at: Utc::now(),
            excess_reason: None,
            items: vec![InputReceiptItem {
                line,
                quantity,
                excess,
                cost,
            }],
            undone: None,
        }
    }

    fn closing(line: i16, quantity: i64, cost: i64) -> InputPurchaseClosing {
        InputPurchaseClosing {
            id: Uuid::now_v7(),
            line,
            quantity,
            cost,
            reason: Some("Acabou no fornecedor".to_string()),
            closed_by: Uuid::now_v7(),
            closed_at: Utc::now(),
            reopened: None,
        }
    }

    /// The delivery and what is missing of each line, its grams and its cents.
    fn told(
        record: InputPurchaseRecord,
        receipts: Vec<InputReceipt>,
        closings: Vec<InputPurchaseClosing>,
    ) -> (Option<&'static str>, Vec<(i64, i64)>) {
        let purchase = InputPurchase::restore(record).unwrap();
        let delivered = Delivered::of(&purchase, &Deliveries { receipts, closings });
        (
            delivered.delivery.map(InputDelivery::as_str),
            delivered
                .lines
                .iter()
                .map(|line| (line.missing, line.missing_cost))
                .collect(),
        )
    }

    const WHOLE: [(i64, i64); 1] = [(3_000_000, 1_000_000)];
    const TWO: [(i64, i64); 2] = [(3_000_000, 660_000), (800_000, 440_000)];

    #[test]
    fn says_what_is_missing_of_one_line() {
        assert_eq!(
            told(waiting(&WHOLE), vec![], vec![]),
            (Some("awaiting"), vec![(3_000_000, 1_000_000)])
        );
        assert_eq!(
            told(
                waiting(&WHOLE),
                vec![receipt(1, 1_000_000, 0, 333_333)],
                vec![]
            ),
            (Some("partial"), vec![(2_000_000, 666_667)])
        );
        assert_eq!(
            told(
                waiting(&WHOLE),
                vec![],
                vec![closing(1, 3_000_000, 1_000_000)]
            ),
            (Some("not_received"), vec![(0, 0)])
        );
    }

    #[test]
    fn says_what_is_missing_of_each_of_two_lines() {
        assert_eq!(
            told(waiting(&TWO), vec![], vec![closing(2, 800_000, 440_000)]),
            (Some("awaiting"), vec![(3_000_000, 660_000), (0, 0)])
        );
        assert_eq!(
            told(
                waiting(&TWO),
                vec![receipt(1, 1_500_000, 0, 330_000)],
                vec![]
            ),
            (
                Some("partial"),
                vec![(1_500_000, 330_000), (800_000, 440_000)]
            )
        );
    }

    #[test]
    fn keeps_two_lines_of_the_same_product_apart() {
        let item = InputPurchaseItem::new(Uuid::now_v7(), 1_000_000, 200_000).unwrap();
        let record = InputPurchaseRecord {
            items: vec![item, item],
            ..waiting(&WHOLE)
        };

        assert_eq!(
            told(record, vec![receipt(2, 1_000_000, 0, 200_000)], vec![]),
            (Some("partial"), vec![(1_000_000, 200_000), (0, 0)])
        );
    }

    #[test]
    fn tells_a_whole_delivery_from_one_with_a_difference() {
        let whole = [(2_000_000, 400_000)];

        assert_eq!(
            told(
                waiting(&whole),
                vec![receipt(1, 2_000_000, 0, 400_000)],
                vec![]
            ),
            (Some("received"), vec![(0, 0)])
        );
        assert_eq!(
            told(
                waiting(&whole),
                vec![receipt(1, 2_100_000, 100_000, 400_000)],
                vec![]
            ),
            (Some("received_with_difference"), vec![(0, 0)])
        );
        assert_eq!(
            told(
                waiting(&whole),
                vec![receipt(1, 1_800_000, 0, 360_000)],
                vec![closing(1, 200_000, 40_000)]
            ),
            (Some("received_with_difference"), vec![(0, 0)])
        );
    }

    #[test]
    fn counts_neither_an_undone_receipt_nor_a_reopened_closing() {
        let undone = InputReceipt {
            undone: Some(undo()),
            ..receipt(1, 1_000_000, 0, 333_333)
        };
        let reopened = InputPurchaseClosing {
            reopened: Some(undo()),
            ..closing(1, 3_000_000, 1_000_000)
        };

        assert_eq!(
            told(waiting(&WHOLE), vec![undone], vec![reopened]),
            (Some("awaiting"), vec![(3_000_000, 1_000_000)])
        );
    }

    #[test]
    fn counts_the_freight_in_what_is_missing() {
        let record = InputPurchaseRecord {
            freight_value: Some(30_000),
            ..waiting(&WHOLE)
        };

        assert_eq!(
            told(record, vec![], vec![]),
            (Some("awaiting"), vec![(3_000_000, 1_030_000)])
        );
    }

    #[test]
    fn a_purchase_that_entered_at_its_register_is_received() {
        let purchase = InputPurchase::restore(InputPurchaseRecord {
            awaits_delivery: false,
            ..waiting(&WHOLE)
        })
        .unwrap();

        let delivered = Delivered::of(&purchase, &Deliveries::default());

        assert_eq!(delivered.delivery, Some(InputDelivery::Received));
        assert_eq!(
            delivered.lines,
            [DeliveredLine {
                received: 3_000_000,
                ..DeliveredLine::default()
            }]
        );
    }

    #[test]
    fn a_purchase_that_does_not_stand_has_no_delivery_and_nothing_missing() {
        let undone = InputPurchaseRecord {
            undone: Some(undo()),
            ..waiting(&WHOLE)
        };
        let canceled = InputPurchaseRecord {
            status: InputPurchaseStatus::Canceled,
            ..waiting(&WHOLE)
        };

        for record in [undone, canceled] {
            assert_eq!(told(record, vec![], vec![]), (None, vec![(0, 0)]));
        }
    }
}
