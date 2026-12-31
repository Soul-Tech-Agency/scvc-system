pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::json;
use shared_kernel::{RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::{CARD_ACCOUNT_CHANGED, CARD_GONE};
use crate::application::usecases::card::has_bills;
use crate::application::usecases::{LabelIds, Repositories, conflict};
use crate::enterprise::entities::commission::CommissionMark;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::value_objects::card_kind::CardKind;

pub fn settlement_json(settlement: &Settlement) -> serde_json::Value {
    json!({
        "id": settlement.id(),
        "company_id": settlement.company_id(),
        "title_id": settlement.title_id(),
        "installment_number": settlement.installment_number(),
        "kind": settlement.kind().as_str(),
        "account_id": settlement.account_id(),
        "offset_id": settlement.offset_id(),
        "intercompany_payment_id": settlement.intercompany_payment_id(),
        "amount": settlement.amount(),
        "interest": settlement.interest(),
        "discount": settlement.discount(),
        "settled_on": settlement.settled_on(),
        "created_at": settlement.created_at(),
        "deleted_at": settlement.deleted_at(),
    })
}

/// A settlement of a broker's bill, with what it closes of each commission.
pub fn marked_json(settlement: &Settlement, marks: &[CommissionMark]) -> serde_json::Value {
    let mut shown = settlement_json(settlement);
    let commissions: Vec<serde_json::Value> = marks
        .iter()
        .filter(|mark| mark.settlement_id == settlement.id())
        .map(|mark| json!({ "commission_id": mark.commission_id, "amount": mark.amount }))
        .collect();
    if !commissions.is_empty() {
        shown["commissions"] = json!(commissions);
    }
    shown
}

pub fn account_changed() -> UseCaseError {
    conflict(
        "card_account_changed",
        "Este cartão debita de outra conta agora. Escolha o cartão de novo.",
    )
}

/// ADR 0053 D3: a payment with a debit card leaves the bank account the card debits now.
pub async fn check_card(
    repositories: &Repositories,
    company_id: Uuid,
    card_id: Uuid,
    account_id: Uuid,
) -> Result<(), UseCaseError> {
    let view = repositories
        .cards
        .find(company_id, card_id)
        .await?
        .ok_or(UseCaseError::NotFound("card"))?;
    if view.card.kind() == CardKind::Credit {
        return Err(has_bills());
    }
    let debited = view.card.bank_account_id();
    if repositories
        .accounts
        .find(company_id, debited)
        .await?
        .is_none()
    {
        return Err(UseCaseError::NotFound("account"));
    }
    if debited != account_id {
        return Err(account_changed());
    }
    Ok(())
}

/// The same refusals when the card changed between the check and the commit.
pub fn card_race(error: UseCaseError) -> UseCaseError {
    match &error {
        UseCaseError::Repository(RepositoryError::Conflict(code)) if code == CARD_GONE => {
            UseCaseError::NotFound("card")
        }
        UseCaseError::Repository(RepositoryError::Conflict(code))
            if code == CARD_ACCOUNT_CHANGED =>
        {
            account_changed()
        }
        _ => error,
    }
}

pub fn label_ids<'a>(settlements: impl Iterator<Item = &'a Settlement>) -> LabelIds {
    let mut ids = LabelIds::default();
    for settlement in settlements {
        ids.accounts.extend(settlement.account_id());
        if settlement.account_id().is_some() {
            ids.settlement_cards.push(settlement.id());
        }
        ids.offsets.extend(settlement.offset_id());
        ids.intercompany_payments
            .extend(settlement.intercompany_payment_id());
    }
    ids
}
