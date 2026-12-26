//! What a card account from before the bills would become (ADR 0053 D12). Figures only: nothing
//! here makes a card, a bill or an entry to save.
use std::collections::BTreeMap;

use chrono::NaiveDate;

use crate::enterprise::entities::credit_card::{CardBill, CreditCard};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

/// Why the system can't say what a movement is on a card with bills. It never guesses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undecided {
    Income,
    Receipt,
    TransferOut,
    TransferFromCard,
    Other,
}

impl Undecided {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Income => "income",
            Self::Receipt => "receipt",
            Self::TransferOut => "transfer_out",
            Self::TransferFromCard => "transfer_from_card",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// In 1 installment: the system never recorded installments.
    Purchase,
    /// A transfer from a bank or cash account.
    Payment,
    Undecided(Undecided),
}

impl Reading {
    /// `other_side` is the kind of the other account of a transfer.
    pub fn of(
        origin: TransactionOrigin,
        direction: CashDirection,
        other_side: Option<AccountKind>,
    ) -> Self {
        use TransactionOrigin::{Intercompany, Manual, Settlement, Transfer};
        match (origin, direction, other_side) {
            (Manual(_) | Settlement(_) | Intercompany(_), CashDirection::Out, _) => Self::Purchase,
            (Transfer(_), CashDirection::In, Some(AccountKind::Bank | AccountKind::Cash)) => {
                Self::Payment
            }
            (Transfer(_), CashDirection::In, Some(AccountKind::Card)) => {
                Self::Undecided(Undecided::TransferFromCard)
            }
            (Transfer(_), CashDirection::Out, _) => Self::Undecided(Undecided::TransferOut),
            (Manual(_), CashDirection::In, _) => Self::Undecided(Undecided::Income),
            (Settlement(_), CashDirection::In, _) => Self::Undecided(Undecided::Receipt),
            _ => Self::Undecided(Undecided::Other),
        }
    }
}

/// A bill as it would be, by the rule of `finance.card_bill_figures`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedBill {
    pub bill: CardBill,
    pub total: i64,
    pub paid: i64,
    pub credit_in: i64,
    pub credit_out: i64,
    pub open_amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionPlan {
    pub bills: Vec<PlannedBill>,
    /// The month of the bill each payment goes to, in the order they came.
    pub paid_months: Vec<NaiveDate>,
}

impl ConversionPlan {
    /// `owed` is what each month's bill holds, `payments` the transfers in the order they were
    /// made. Each one goes whole to the oldest bill that owes; what passes is credit for the next
    /// ones. With nothing owed it goes to the last bill.
    pub fn new(
        card: &CreditCard,
        owed: impl IntoIterator<Item = (NaiveDate, i64)>,
        payments: &[(NaiveDate, i64)],
    ) -> Self {
        let mut months: BTreeMap<NaiveDate, (i64, i64)> = BTreeMap::new();
        for (month, amount) in owed {
            months.entry(month).or_default().0 += amount;
        }
        let mut paid_months = Vec::with_capacity(payments.len());
        for (on, amount) in payments {
            let month = figures(&months)
                .find(|(_, figure)| figure.open_amount > 0)
                .map(|(month, _)| month)
                .or_else(|| months.keys().next_back().copied())
                .unwrap_or_else(|| card.month_of(*on));
            months.entry(month).or_default().1 += amount;
            paid_months.push(month);
        }
        let bills = figures(&months)
            .map(|(month, figure)| PlannedBill {
                bill: card.bill(month),
                total: figure.total,
                paid: figure.paid,
                credit_in: figure.credit_in,
                credit_out: figure.credit_out,
                open_amount: figure.open_amount,
            })
            .collect();
        Self { bills, paid_months }
    }

    pub fn open_amount(&self) -> i64 {
        self.bills.iter().map(|bill| bill.open_amount).sum()
    }

    /// What is left after the last bill, with no bill to lower.
    pub fn credit_left(&self) -> i64 {
        self.bills.last().map_or(0, |last| last.credit_out)
    }
}

struct Figure {
    total: i64,
    paid: i64,
    credit_in: i64,
    credit_out: i64,
    open_amount: i64,
}

fn figures(
    months: &BTreeMap<NaiveDate, (i64, i64)>,
) -> impl Iterator<Item = (NaiveDate, Figure)> + '_ {
    let mut credit = 0;
    months.iter().map(move |(month, (total, paid))| {
        let left = total - paid - credit;
        let figure = Figure {
            total: *total,
            paid: *paid,
            credit_in: credit,
            credit_out: (-left).max(0),
            open_amount: left.max(0),
        };
        credit = figure.credit_out;
        (*month, figure)
    })
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::enterprise::entities::credit_card::BillDays;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn card() -> CreditCard {
        CreditCard::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            date("2026-01-01"),
            None,
            BillDays::new(25, 5).unwrap(),
            std::iter::empty(),
        )
        .unwrap()
    }

    fn plan(owed: &[(&str, i64)], payments: &[(&str, i64)]) -> ConversionPlan {
        let of = |list: &[(&str, i64)]| -> Vec<(NaiveDate, i64)> {
            list.iter()
                .map(|(day, amount)| (date(day), *amount))
                .collect()
        };
        ConversionPlan::new(&card(), of(owed), &of(payments))
    }

    fn open(plan: &ConversionPlan) -> Vec<(i64, i64, i64)> {
        plan.bills
            .iter()
            .map(|bill| (bill.credit_in, bill.open_amount, bill.credit_out))
            .collect()
    }

    #[test]
    fn a_transfer_goes_whole_to_the_oldest_bill_that_owes() {
        let plan = plan(
            &[
                ("2026-01-01", 500),
                ("2026-02-01", 300),
                ("2026-03-01", 200),
            ],
            &[
                ("2026-02-05", 200),
                ("2026-02-06", 400),
                ("2026-03-05", 100),
            ],
        );

        assert_eq!(
            plan.paid_months,
            [date("2026-01-01"), date("2026-01-01"), date("2026-02-01")]
        );
        assert_eq!(open(&plan), [(0, 0, 100), (100, 100, 0), (0, 200, 0)]);
        assert_eq!((plan.open_amount(), plan.credit_left()), (300, 0));
    }

    #[test]
    fn what_passes_the_last_bill_is_credit_left() {
        let plan = plan(
            &[("2026-01-01", 500)],
            &[("2026-02-05", 600), ("2026-02-06", 50)],
        );

        assert_eq!((plan.open_amount(), plan.credit_left()), (0, 150));
        assert_eq!(plan.paid_months, [date("2026-01-01"); 2]);
    }

    #[test]
    fn a_transfer_with_no_bill_makes_the_one_of_its_date() {
        let plan = plan(&[], &[("2026-01-26", 100)]);

        assert_eq!(plan.paid_months, [date("2026-02-01")]);
        assert_eq!(plan.credit_left(), 100);
        assert_eq!(super::ConversionPlan::new(&card(), [], &[]).bills, []);
    }

    #[test]
    fn only_what_is_certain_is_read() {
        use CashDirection::{In, Out};
        let id = Uuid::now_v7();
        let (manual, settled) = (
            TransactionOrigin::Manual(id),
            TransactionOrigin::Settlement(id),
        );
        let (moved, other) = (
            TransactionOrigin::Transfer(id),
            TransactionOrigin::Intercompany(id),
        );
        for (origin, direction, side, reading) in [
            (manual, Out, None, Reading::Purchase),
            (settled, Out, None, Reading::Purchase),
            (other, Out, None, Reading::Purchase),
            (moved, In, Some(AccountKind::Bank), Reading::Payment),
            (moved, In, Some(AccountKind::Cash), Reading::Payment),
            (
                moved,
                In,
                Some(AccountKind::Card),
                Reading::Undecided(Undecided::TransferFromCard),
            ),
            (moved, In, None, Reading::Undecided(Undecided::Other)),
            (
                moved,
                Out,
                Some(AccountKind::Bank),
                Reading::Undecided(Undecided::TransferOut),
            ),
            (manual, In, None, Reading::Undecided(Undecided::Income)),
            (settled, In, None, Reading::Undecided(Undecided::Receipt)),
            (other, In, None, Reading::Undecided(Undecided::Other)),
        ] {
            assert_eq!(
                Reading::of(origin, direction, side),
                reading,
                "{origin:?} {direction:?} {side:?}"
            );
        }
    }
}
