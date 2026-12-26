use std::collections::BTreeMap;

use chrono::NaiveDate;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{before_start, bill_touches};
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::{Repositories, invalid, period_lock};
use crate::enterprise::entities::credit_card::{CardEntry, open_after};
use crate::enterprise::value_objects::period_touch::{PeriodTouch, under_horizon};

const PAYS: [&str; 3] = [
    "transaction:create",
    "input_purchase:create",
    "employee_payment:create",
];

pub struct GetPurchaseBillsRequest {
    pub card_id: Uuid,
    /// What the card would pay: amount + interest − discount.
    pub amount: i64,
    pub settled_on: NaiveDate,
    pub installments: Option<i16>,
}

/// One installment and the bill it would enter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseBill {
    pub installment: i16,
    pub month: NaiveDate,
    pub closes_on: NaiveDate,
    pub due_on: NaiveDate,
    pub amount: i64,
    /// What the bill has open after the purchase: a credit it receives leaves less. Only for who
    /// reads the bill.
    pub open_amount: Option<i64>,
    /// The bill holds something and nothing of it is open.
    pub paid: bool,
    /// The month was already checked against the printed bill.
    pub closed: bool,
}

pub struct GetPurchaseBillsResponse {
    pub data: Vec<PurchaseBill>,
    /// The settlement would be refused with `period_closed`.
    pub refused: bool,
    /// Bills out of the purchase that owe more after it (AC-25). Only for who reads the bills.
    pub reopened: Vec<ReopenedBill>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReopenedBill {
    pub due_on: NaiveDate,
    pub open_amount: i64,
}

pub struct GetPurchaseBillsUseCase {
    repositories: Repositories,
}

impl GetPurchaseBillsUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    /// Whoever may record one of the purchases a card pays; it writes nothing.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPurchaseBillsRequest,
    ) -> Result<GetPurchaseBillsResponse, UseCaseError> {
        if !PAYS.iter().any(|permission| actor.has(permission)) {
            actor.require("settlement:create")?;
        }
        capped_money("amount", request.amount)?;
        if request.amount <= 0 {
            return Err(invalid("amount", "O valor deve ser maior que zero."));
        }
        let company_id = actor.company_id();
        let card = self
            .repositories
            .cards
            .find(company_id, request.card_id)
            .await?
            .and_then(|view| view.credit)
            .ok_or(UseCaseError::NotFound("card"))?
            .card;
        if request.settled_on < card.controlled_from() {
            return Err(before_start(&card));
        }
        let entry = CardEntry::purchase(
            &card,
            Uuid::nil(),
            request.settled_on,
            request.amount,
            request.installments.unwrap_or(1),
        )?;

        let mut changes = Changes::default();
        changes.periods.push(PeriodTouch::account(
            company_id,
            card.account_id(),
            request.settled_on,
        ));
        changes.periods.extend(bill_touches(&card, &entry));
        let refused = period_lock::first_closed(&self.repositories, &changes)
            .await?
            .is_some();
        let last_closed = self
            .repositories
            .credit_cards
            .bills_closed_through(company_id, &[card.account_id()])
            .await?
            .remove(&card.account_id());
        let figures = self
            .repositories
            .credit_cards
            .figures(company_id, card.card_id())
            .await?;

        let open = if actor.has("title:read") {
            open_after(&figures, &entry)
        } else {
            BTreeMap::new()
        };
        let data = entry
            .installments
            .iter()
            .map(|part| {
                let saved = figures.iter().find(|bill| bill.bill.month == part.month);
                let bill = saved.map_or_else(|| card.bill(part.month), |saved| saved.bill.clone());
                PurchaseBill {
                    installment: part.number,
                    month: bill.month,
                    closes_on: bill.closes_on,
                    due_on: bill.due_on,
                    amount: part.amount,
                    open_amount: open.get(&part.month).copied(),
                    paid: saved.is_some_and(|bill| bill.total > 0 && bill.open_amount == 0),
                    closed: last_closed.is_some_and(|last| under_horizon(last, part.month)),
                }
            })
            .collect();
        let reopened = figures
            .iter()
            .filter(|bill| {
                !entry
                    .installments
                    .iter()
                    .any(|part| part.month == bill.bill.month)
            })
            .filter_map(|bill| {
                let open_amount = *open.get(&bill.bill.month)?;
                (open_amount > bill.open_amount).then_some(ReopenedBill {
                    due_on: bill.bill.due_on,
                    open_amount,
                })
            })
            .collect();
        Ok(GetPurchaseBillsResponse {
            data,
            refused,
            reopened,
        })
    }
}
