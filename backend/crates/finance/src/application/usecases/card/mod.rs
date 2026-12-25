pub mod bill_to_close;
pub mod get;
pub mod get_bill;
pub mod list;
pub mod list_bills;
pub mod pay_bill;
pub mod purchase_bills;
pub mod register;
pub mod remove;
pub mod remove_payment;
pub mod update;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::{RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::card_repository::CardView;
use crate::application::repositories::traits::credit_card_repository::CreditCardLock;
use crate::application::repositories::traits::unit_of_work::{CARD_ACCOUNT_GONE, Changes, Stored};
use crate::application::usecases::account::name_in_use;
use crate::application::usecases::{Repositories, invalid, rule};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::card::Card;
use crate::enterprise::entities::credit_card::{CardBill, CardEntry, CreditCard};
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::calendar::format_date;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub const PERSONAL_FIELDS: [&str; 2] = ["/name", "/last_digits"];

/// ADR 0053 D2: credit cards are offered only when C2 to C5 are in the same release.
pub const CREDIT_CARDS_OFFERED: bool = false;

pub fn card_json(card: &Card) -> serde_json::Value {
    json!({
        "id": card.id(),
        "company_id": card.company_id(),
        "kind": card.kind().as_str(),
        "name": card.name(),
        "brand": card.brand(),
        "last_digits": card.last_digits(),
        "bank_account_id": card.bank_account_id(),
        "created_at": card.created_at(),
        "deleted_at": card.deleted_at(),
    })
}

pub fn credit_json(card: &CreditCard) -> serde_json::Value {
    json!({
        "account_id": card.account_id(),
        "controlled_from": card.controlled_from(),
        "limit": card.limit(),
        "closing_day": card.days().closing(),
        "due_day": card.days().due(),
    })
}

fn bills_json<'a>(bills: impl Iterator<Item = &'a CardBill>) -> serde_json::Value {
    bills
        .map(|bill| {
            json!({
                "id": bill.id,
                "closes_on": bill.closes_on,
                "due_on": bill.due_on,
            })
        })
        .collect()
}

/// The card's place in the lock order, with what the use case read of it.
pub fn credit_lock(view: &CardView) -> CreditCardLock {
    CreditCardLock {
        card_id: view.card.id(),
        company_id: view.card.company_id(),
        version: view.card.version(),
        nothing_owed: false,
    }
}

pub fn before_start(card: &CreditCard) -> UseCaseError {
    rule(
        "card_before_start",
        &format!(
            "Este cartão tem faturas a partir de {}. Para acertar algo de antes, lance um encargo ou um reembolso na fatura.",
            format_date(card.controlled_from())
        ),
    )
}

pub fn has_bills() -> UseCaseError {
    rule(
        "card_has_bills",
        "Este cartão tem faturas. Para usar o cartão, estorne e lance de novo escolhendo o cartão.",
    )
}

/// The account of a credit card changes and leaves only through its card.
pub fn account_of_card() -> UseCaseError {
    rule(
        "card_has_bills",
        "Esta conta é de um cartão de crédito. Altere ou remova pelo cartão.",
    )
}

/// Neither side of a bill's payment, nor its interest, changes by itself.
pub fn transaction_of_bill() -> UseCaseError {
    rule(
        "transaction_of_card_bill",
        "Este lançamento é do pagamento de uma fatura: estorne o pagamento para mudar ou remover.",
    )
}

fn moves_money(before: Option<&Transaction>, after: &Transaction) -> bool {
    before.is_none_or(|before| {
        before.account_id() != after.account_id()
            || before.direction() != after.direction()
            || before.amount() != after.amount()
            || before.occurred_on() != after.occurred_on()
            || before.deleted_at() != after.deleted_at()
    })
}

/// ADR 0053 D4, "money on a card always has its entry": a transaction these changes write on a
/// card with bills, or take from it, comes with its entry, and is never dated before the card's
/// start. `saved` holds the stored copies of the changed ones.
pub async fn check_bills(
    repositories: &Repositories,
    changes: &Changes,
    saved: &[Transaction],
) -> Result<(), UseCaseError> {
    let written: Vec<&Transaction> = changes
        .transactions
        .iter()
        .map(Stored::entity)
        .flat_map(|after| {
            let before = saved.iter().find(|saved| saved.id() == after.id());
            let sides = moves_money(before, after).then(|| before.into_iter().chain([after]));
            sides.into_iter().flatten()
        })
        .collect();
    let mut companies: Vec<Uuid> = written.iter().map(|side| side.company_id()).collect();
    companies.sort();
    companies.dedup();
    let mut cards = Vec::new();
    for company_id in companies {
        let mut accounts: Vec<Uuid> = written
            .iter()
            .filter(|side| side.company_id() == company_id)
            .map(|side| side.account_id())
            .collect();
        accounts.sort();
        accounts.dedup();
        cards.extend(
            repositories
                .credit_cards
                .of_accounts(company_id, &accounts)
                .await?,
        );
    }
    let entered = |id: Uuid| {
        changes
            .credit
            .entries
            .iter()
            .any(|entry| entry.entity().transaction_id == Some(id))
            || changes
                .credit
                .payments
                .iter()
                .any(|change| change.payment().card_transaction_id == id)
    };
    for side in written {
        let Some(card) = cards
            .iter()
            .find(|card| card.account_id() == side.account_id())
        else {
            continue;
        };
        if side.occurred_on() < card.controlled_from() {
            return Err(before_start(card));
        }
        if !entered(side.id()) {
            return Err(has_bills());
        }
    }
    Ok(())
}

/// The months of the bills an entry enters or leaves (step 1 of ADR 0053 D4's lock order).
pub fn bill_touches<'a>(
    card: &CreditCard,
    entry: &'a CardEntry,
) -> impl Iterator<Item = PeriodTouch> + use<'a> {
    let (company_id, account_id) = (card.company_id(), card.account_id());
    entry
        .installments
        .iter()
        .map(move |part| PeriodTouch::bill(company_id, account_id, part.month))
}

/// The bills an entry falls in, each written only when the card has none of that month.
pub fn bills_of(card: &CreditCard, months: impl Iterator<Item = NaiveDate>) -> Vec<CardBill> {
    months.map(|month| card.bill(month)).collect()
}

async fn bank_account(
    repositories: &Repositories,
    company_id: Uuid,
    account_id: Uuid,
) -> Result<Account, UseCaseError> {
    let account = repositories
        .accounts
        .find(company_id, account_id)
        .await?
        .ok_or(UseCaseError::NotFound("account"))?;
    if account.kind() != AccountKind::Bank {
        return Err(invalid(
            "bank_account_id",
            "Escolha uma conta do tipo Banco.",
        ));
    }
    Ok(account)
}

fn refused(error: UseCaseError) -> UseCaseError {
    match &error {
        UseCaseError::Repository(RepositoryError::Conflict(code)) if code == CARD_ACCOUNT_GONE => {
            UseCaseError::NotFound("account")
        }
        _ => name_in_use(error),
    }
}
