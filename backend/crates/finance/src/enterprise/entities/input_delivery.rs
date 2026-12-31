use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::value_objects::calendar::{date_of, format_date};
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

fn invalid_items(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "items",
        message: message.to_string(),
    }
}

impl Deliveries {
    /// The items of a new receipt, from what `arrived` of each line. Beyond what is missing it is
    /// excess, which enters at no cost. What completes a line takes all the cost still to come;
    /// less than that, its share of the item's cost, rounded down.
    pub fn receive(
        &self,
        purchase: &InputPurchase,
        arrived: &[(i16, i64)],
    ) -> Result<Vec<InputReceiptItem>, DomainError> {
        if arrived.is_empty() {
            return Err(invalid_items("Informe a quantidade de pelo menos um item."));
        }
        if arrived.iter().any(|(_, quantity)| *quantity <= 0) {
            return Err(invalid_items("A quantidade deve ser maior que zero."));
        }
        let before = Delivered::of(purchase, self);
        let lines: HashMap<i16, (i64, i64, DeliveredLine)> = (1_i16..)
            .zip(purchase.items().iter().zip(purchase.stock_costs()))
            .zip(before.lines)
            .map(|((number, (item, cost)), line)| (number, (item.quantity(), cost, line)))
            .collect();
        let mut seen = HashSet::new();
        let mut items = Vec::with_capacity(arrived.len());
        for &(line, quantity) in arrived {
            let Some((bought, total, before)) = lines.get(&line).filter(|_| seen.insert(line))
            else {
                return Err(invalid_items(
                    "Um item do recebimento não existe nesta compra.",
                ));
            };
            let closed_at = self
                .closings
                .iter()
                .filter(|closing| closing.line == line && closing.reopened.is_none())
                .map(|closing| closing.closed_at)
                .max();
            if let Some(closed_at) = closed_at {
                return Err(DomainError::Rule {
                    code: "input_item_closed",
                    message: format!(
                        "O que faltava deste item foi encerrado em {}. Se ele chegou, reabra antes, para entrar com o custo.",
                        format_date(date_of(closed_at))
                    ),
                });
            }
            if before.received.checked_add(quantity).is_none() {
                return Err(invalid_items("Quantidade grande demais."));
            }
            let part = quantity.min(before.missing);
            let cost = if part == 0 {
                0
            } else if part == before.missing {
                before.missing_cost
            } else {
                let share = i128::from(*total) * i128::from(part) / i128::from(*bought);
                i64::try_from(share)
                    .unwrap_or(i64::MAX)
                    .min(before.missing_cost)
            };
            items.push(InputReceiptItem {
                line,
                quantity,
                excess: quantity - part,
                cost,
            });
        }
        Ok(items)
    }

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

    /// All that is missing of each of the `lines`, with its cost, to close as what won't come.
    pub fn rest_of(
        &self,
        purchase: &InputPurchase,
        lines: &[i16],
    ) -> Result<Vec<(i16, DeliveredLine)>, DomainError> {
        let refused = |message: &str| DomainError::Invalid {
            field: "lines",
            message: message.to_string(),
        };
        if lines.is_empty() {
            return Err(refused("Escolha pelo menos um item."));
        }
        let mut missing: HashMap<i16, DeliveredLine> = (1_i16..)
            .zip(Delivered::of(purchase, self).lines)
            .filter(|(_, line)| line.missing > 0)
            .collect();
        lines
            .iter()
            .map(|line| Some((*line, missing.remove(line)?)))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| refused("Não falta nada deste item."))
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

    /// The excess and the cost of each load of the first line, one after the other.
    fn loads(record: InputPurchaseRecord, quantities: &[i64]) -> Vec<(i64, i64)> {
        let purchase = InputPurchase::restore(record).unwrap();
        let mut deliveries = Deliveries::default();
        for &quantity in quantities {
            let items = deliveries.receive(&purchase, &[(1, quantity)]).unwrap();
            deliveries.receipts.push(InputReceipt {
                items,
                ..receipt(1, 1, 0, 0)
            });
        }
        deliveries
            .receipts
            .iter()
            .map(|receipt| (receipt.items[0].excess, receipt.items[0].cost))
            .collect()
    }

    fn refused(deliveries: &Deliveries, arrived: &[(i16, i64)]) -> String {
        let purchase = InputPurchase::restore(waiting(&TWO)).unwrap();
        match deliveries.receive(&purchase, arrived) {
            Err(DomainError::Invalid { message, .. } | DomainError::Rule { message, .. }) => {
                message
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn each_load_takes_its_share_and_the_one_that_completes_takes_what_is_left() {
        const TON: i64 = 1_000_000;
        assert_eq!(
            loads(waiting(&WHOLE), &[TON, TON, TON]),
            [(0, 333_333), (0, 333_333), (0, 333_334)]
        );
        assert_eq!(
            loads(waiting(&TWO), &[1_500_000, 1_500_000]),
            [(0, 330_000), (0, 330_000)]
        );
    }

    #[test]
    fn what_passes_the_purchase_enters_at_no_cost() {
        let bought = [(2_000_000, 400_000)];
        assert_eq!(loads(waiting(&bought), &[2_100_000]), [(100_000, 400_000)]);
        assert_eq!(
            loads(waiting(&bought), &[2_000_000, 100_000]),
            [(0, 400_000), (100_000, 0)]
        );
    }

    #[test]
    fn one_line_never_makes_up_for_the_other() {
        let purchase = InputPurchase::restore(waiting(&TWO)).unwrap();

        let items = Deliveries::default()
            .receive(&purchase, &[(1, 3_100_000), (2, 700_000)])
            .unwrap();

        let taken: Vec<_> = items.iter().map(|item| (item.excess, item.cost)).collect();
        assert_eq!(taken, [(100_000, 660_000), (0, 385_000)]);
    }

    #[test]
    fn what_was_undone_comes_back_with_the_cost_it_had_taken() {
        let purchase = InputPurchase::restore(waiting(&WHOLE)).unwrap();
        let mut deliveries = Deliveries {
            receipts: vec![
                receipt(1, 1_000_000, 0, 333_333),
                receipt(1, 1_000_000, 0, 333_333),
                receipt(1, 1_000_000, 0, 333_334),
            ],
            closings: vec![],
        };
        deliveries.receipts[1].undone = Some(undo());

        let half = deliveries.receive(&purchase, &[(1, 500_000)]).unwrap();
        let whole = deliveries.receive(&purchase, &[(1, 1_000_000)]).unwrap();

        assert_eq!(half[0].cost, 166_666);
        assert_eq!(whole[0].cost, 333_333);
    }

    #[test]
    fn the_rest_of_a_line_is_all_that_is_missing_of_it() {
        let purchase = InputPurchase::restore(waiting(&TWO)).unwrap();
        let mut deliveries = Deliveries {
            receipts: vec![receipt(1, 1_800_000, 0, 396_000)],
            closings: vec![],
        };
        let rest = |deliveries: &Deliveries, lines: &[i16]| {
            deliveries.rest_of(&purchase, lines).map(|rest| {
                rest.iter()
                    .map(|(line, rest)| (*line, rest.missing, rest.missing_cost))
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(
            rest(&deliveries, &[2, 1]).unwrap(),
            [(2, 800_000, 440_000), (1, 1_200_000, 264_000)]
        );

        deliveries.closings.push(closing(1, 1_200_000, 264_000));
        for lines in [&[][..], &[1], &[2, 1], &[2, 2], &[0], &[3]] {
            assert!(rest(&deliveries, lines).is_err(), "{lines:?}");
        }
        deliveries.receipts[0].undone = Some(undo());
        assert_eq!(rest(&deliveries, &[1]).unwrap(), [(1, 1_800_000, 396_000)]);
    }

    #[test]
    fn a_receipt_names_lines_of_the_purchase_once_and_more_than_zero() {
        let none = Deliveries::default();
        let received = Deliveries {
            receipts: vec![receipt(1, 1, 0, 0)],
            closings: vec![],
        };
        let closed = Deliveries {
            receipts: vec![],
            closings: vec![closing(1, 3_000_000, 660_000)],
        };
        let unknown = "Um item do recebimento não existe nesta compra.";

        assert_eq!(
            refused(&none, &[]),
            "Informe a quantidade de pelo menos um item."
        );
        assert_eq!(
            refused(&none, &[(1, 5), (2, 0)]),
            "A quantidade deve ser maior que zero."
        );
        for arrived in [&[(0, 5)][..], &[(3, 5)], &[(1, 5), (1, 5)]] {
            assert_eq!(refused(&none, arrived), unknown);
        }
        assert_eq!(
            refused(&received, &[(1, i64::MAX)]),
            "Quantidade grande demais."
        );
        assert!(refused(&closed, &[(1, 5)]).starts_with("O que faltava deste item foi encerrado"));
        let purchase = InputPurchase::restore(waiting(&TWO)).unwrap();
        assert!(closed.receive(&purchase, &[(2, 5)]).is_ok());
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
