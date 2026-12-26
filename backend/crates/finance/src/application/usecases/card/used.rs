//! The card of the company that a payment, a receipt or a lançamento names (ADR 0053 D3, D4, D9).
use chrono::NaiveDate;
use serde_json::{Value, json};
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::{before_start, bill_touches, bills_of, credit_lock};
use crate::application::repositories::traits::credit_card_repository::CreditCardLock;
use crate::application::repositories::traits::unit_of_work::{CardMark, Changes, Stored};
use crate::application::usecases::settlement::{account_changed, check_card};
use crate::application::usecases::{Repositories, invalid};
use crate::enterprise::entities::credit_card::{CardEntry, CreditCard};
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::value_objects::cash_direction::CashDirection;

/// What the request says about the card, and the money it goes with.
#[derive(Debug, Clone, Copy)]
pub struct CardUse {
    pub card_id: Option<Uuid>,
    pub installments: Option<i16>,
    pub account_id: Uuid,
    pub direction: CashDirection,
    pub on: NaiveDate,
}

pub struct UsedCard {
    id: Uuid,
    installments: i16,
    credit: Option<(CreditCardLock, CreditCard)>,
}

impl UsedCard {
    /// A credit card on its own account, or a debit card on the bank account it debits now.
    pub async fn find(
        repositories: &Repositories,
        company_id: Uuid,
        asked: CardUse,
    ) -> Result<Option<Self>, UseCaseError> {
        let credit = match asked.card_id {
            Some(id) => credit_on(repositories, company_id, id, asked.account_id).await?,
            None => None,
        };
        match (&credit, asked.installments) {
            (None, Some(_)) => {
                return Err(invalid(
                    "installments",
                    "As parcelas são só do cartão de crédito.",
                ));
            }
            (Some(_), Some(parts)) if asked.direction == CashDirection::In && parts != 1 => {
                return Err(invalid(
                    "installments",
                    "O que o cartão recebe entra inteiro na fatura da data.",
                ));
            }
            (Some((_, card)), _) if asked.on < card.controlled_from() => {
                return Err(before_start(card));
            }
            _ => {}
        }
        Ok(asked.card_id.map(|id| Self {
            id,
            installments: asked.installments.unwrap_or(1),
            credit,
        }))
    }

    pub fn is_credit(&self) -> bool {
        self.credit.is_some()
    }

    /// Puts the transaction on the card: what goes out of a credit card is a purchase in its
    /// bills, what comes in is a credit on the bill of the date, and a debit card is a mark.
    /// Answers what the audit says of it.
    pub fn enter(
        self,
        transaction: &Transaction,
        changes: &mut Changes,
    ) -> Result<Value, DomainError> {
        let Some((lock, card)) = self.credit else {
            changes.card_marks.push(CardMark {
                transaction_id: transaction.id(),
                company_id: transaction.company_id(),
                account_id: transaction.account_id(),
                card_id: Some(self.id),
            });
            return Ok(json!({ "card_id": self.id }));
        };
        let (id, on, amount) = (
            transaction.id(),
            transaction.occurred_on(),
            transaction.amount(),
        );
        let entry = match transaction.direction() {
            CashDirection::Out => CardEntry::purchase(&card, id, on, amount, self.installments)?,
            CashDirection::In => CardEntry::credit(&card, id, on, amount),
        };
        let bills: Vec<Value> = entry
            .installments
            .iter()
            .map(|part| json!({ "month": part.month, "amount": part.amount }))
            .collect();
        changes.periods.extend(bill_touches(&card, &entry));
        changes.credit.locks.push(lock);
        changes.credit.bills = bills_of(&card, entry.installments.iter().map(|part| part.month));
        changes.credit.entries.push(Stored::New(entry));
        Ok(json!({ "card_id": self.id, "bills": bills }))
    }
}

async fn credit_on(
    repositories: &Repositories,
    company_id: Uuid,
    card_id: Uuid,
    account_id: Uuid,
) -> Result<Option<(CreditCardLock, CreditCard)>, UseCaseError> {
    let view = repositories
        .cards
        .find(company_id, card_id)
        .await?
        .ok_or(UseCaseError::NotFound("card"))?;
    let lock = credit_lock(&view);
    let Some(credit) = view.credit else {
        check_card(repositories, company_id, card_id, account_id).await?;
        return Ok(None);
    };
    if credit.card.account_id() != account_id {
        return Err(account_changed());
    }
    Ok(Some((lock, credit.card)))
}

/// Adds to an audited record what [`UsedCard::enter`] answered.
pub fn with_card(after: &mut Value, card: Value) {
    if let (Some(after), Value::Object(card)) = (after.as_object_mut(), card) {
        after.extend(card);
    }
}
