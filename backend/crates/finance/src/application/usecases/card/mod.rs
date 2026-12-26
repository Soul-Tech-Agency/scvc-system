pub mod bill_to_close;
pub mod carry;
pub mod charge;
pub mod get;
pub mod get_bill;
pub mod list;
pub mod list_bills;
pub mod move_entry;
pub mod pay_bill;
pub mod preview;
pub mod purchase_bills;
pub mod refund;
pub mod register;
pub mod remove;
pub mod remove_entry;
pub mod remove_payment;
pub mod update;
pub mod used;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::idempotency::key_reused;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::card_repository::CardView;
use crate::application::repositories::traits::credit_card_repository::{
    CreditCardLock, EntryView, REFUND_OVER_PURCHASE,
};
use crate::application::repositories::traits::unit_of_work::{CARD_ACCOUNT_GONE, Changes, Stored};
use crate::application::usecases::account::name_in_use;
use crate::application::usecases::{Repositories, conflict, invalid, record_removed, rule};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::card::Card;
use crate::enterprise::entities::credit_card::{CardBill, CardEntry, CreditCard};
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::calendar::format_date;
use crate::enterprise::value_objects::card_kind::CardKind;
use crate::enterprise::value_objects::period_touch::PeriodTouch;

pub const PERSONAL_FIELDS: [&str; 2] = ["/name", "/last_digits"];

/// ADR 0053 D2: credit cards, and what other people pay, are offered only when C2 to C5 are in the same release.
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

/// A charge or a refund changes and leaves only by its entry on the bill.
pub fn transaction_on_card() -> UseCaseError {
    rule(
        "transaction_on_card",
        "Este lançamento é de um cartão de crédito: estorne pela fatura para mudar ou remover.",
    )
}

/// ADR 0053 AC-26: a manual entry of money names no card, credit or debit.
pub fn no_money_in() -> UseCaseError {
    invalid(
        "card_id",
        "Uma entrada de dinheiro não usa cartão. Escolha a conta que recebeu ou, no cartão de crédito, lance um reembolso ou pague a fatura.",
    )
}

/// What only exists beside credit cards, asked while they are not offered.
pub fn credit_not_offered() -> UseCaseError {
    rule(
        "credit_cards_not_offered",
        "O cartão de crédito ainda não está disponível no sistema.",
    )
}

fn open_changed() -> UseCaseError {
    conflict(
        "conflict",
        "O valor em aberto desta fatura mudou. Confira e tente de novo.",
    )
}

fn entry_json(entry: &CardEntry) -> serde_json::Value {
    json!({
        "id": entry.id,
        "card_id": entry.card_id,
        "kind": entry.kind.as_str(),
        "transaction_id": entry.transaction_id,
        "shift": entry.shift,
        "installments": entry
            .installments
            .iter()
            .map(|part| json!({
                "number": part.number,
                "month": part.month.format("%Y-%m").to_string(),
                "amount": part.amount,
            }))
            .collect::<Vec<_>>(),
        "reversed_at": entry.reversed_at,
    })
}

/// A live credit card and its place in the lock order.
async fn credit_card(
    repositories: &Repositories,
    company_id: Uuid,
    card_id: Uuid,
) -> Result<(CreditCardLock, CreditCard), UseCaseError> {
    let view = repositories
        .cards
        .find(company_id, card_id)
        .await?
        .ok_or(UseCaseError::NotFound("card"))?;
    let lock = credit_lock(&view);
    let credit = view.credit.ok_or(UseCaseError::NotFound("card"))?;
    Ok((lock, credit.card))
}

fn card_removed() -> UseCaseError {
    rule(
        "card_removed",
        "O cartão desta fatura foi removido. Nada mais muda nela.",
    )
}

/// The card a new entry goes to. Only who reads the cards or their bills learns that it was
/// removed.
async fn card_to_enter(
    repositories: &Repositories,
    actor: &Actor,
    card_id: Uuid,
) -> Result<(CreditCardLock, CreditCard), UseCaseError> {
    let company_id = actor.company_id();
    let found = credit_card(repositories, company_id, card_id).await;
    let sees_cards = actor.has("account:read") || actor.has("title:read");
    if !sees_cards || !matches!(found, Err(UseCaseError::NotFound(_))) {
        return found;
    }
    match repositories.cards.label(company_id, card_id).await? {
        Some(label) if label.kind == CardKind::Credit => Err(card_removed()),
        _ => found,
    }
}

/// The card of an entry or a bill that is about to change.
pub async fn card_of_entry(
    repositories: &Repositories,
    company_id: Uuid,
    card_id: Uuid,
) -> Result<(CreditCardLock, CreditCard), UseCaseError> {
    match credit_card(repositories, company_id, card_id).await {
        Err(UseCaseError::NotFound(_)) => Err(card_removed()),
        other => other,
    }
}

/// The entry an answer shows, as it is now. Only who reads the bills learns, by a request sent
/// again, that it was moved since.
async fn shown(
    repositories: &Repositories,
    actor: &Actor,
    id: Uuid,
) -> Result<EntryView, UseCaseError> {
    let view = repositories
        .credit_cards
        .entry(actor.company_id(), id)
        .await?
        .ok_or_else(record_removed)?;
    if view.entry.shift != 0 && !actor.has("title:read") {
        return Err(key_reused());
    }
    Ok(view)
}

/// An entry can't leave its bills while one of them has a payment.
pub async fn check_unpaid(
    repositories: &Repositories,
    entry: &CardEntry,
) -> Result<(), UseCaseError> {
    let figures = repositories
        .credit_cards
        .figures(entry.company_id, entry.card_id)
        .await?;
    let paid = figures.iter().find(|figures| {
        figures.paid > 0
            && entry
                .installments
                .iter()
                .any(|part| part.month == figures.bill.month)
    });
    match paid {
        Some(paid) => Err(rule(
            "card_bill_has_payment",
            &format!(
                "A fatura que vence em {} já tem pagamento. Estorne o pagamento da fatura antes.",
                format_date(paid.bill.due_on)
            ),
        )),
        None => Ok(()),
    }
}

pub fn purchase_has_refund() -> UseCaseError {
    rule(
        "card_purchase_has_refund",
        "Esta compra tem reembolso. Estorne o reembolso antes.",
    )
}

pub fn over_purchase() -> UseCaseError {
    rule(
        REFUND_OVER_PURCHASE,
        "O reembolso passa do valor da compra.",
    )
}

/// A purchase or a charge with a live refund stays (ADR 0053 D8).
pub fn check_not_refunded(view: &EntryView) -> Result<(), UseCaseError> {
    if view.refunded > 0 {
        return Err(purchase_has_refund());
    }
    Ok(())
}

/// The entry a purchase with a credit card left on its bills, none of them with a payment.
pub async fn purchase_to_undo(
    repositories: &Repositories,
    company_id: Uuid,
    transaction_id: Uuid,
) -> Result<Option<(CreditCardLock, CreditCard, CardEntry)>, UseCaseError> {
    let credit_cards = &repositories.credit_cards;
    let Some(entry) = credit_cards.entry_of(company_id, transaction_id).await? else {
        return Ok(None);
    };
    if let Some(view) = credit_cards.entry(company_id, entry.id).await? {
        check_not_refunded(&view)?;
    }
    check_unpaid(repositories, &entry).await?;
    let (lock, card) = card_of_entry(repositories, company_id, entry.card_id).await?;
    Ok(Some((lock, card, entry)))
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

fn not_a_bank() -> UseCaseError {
    invalid("bank_account_id", "Escolha uma conta do tipo Banco.")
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
        return Err(not_a_bank());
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
