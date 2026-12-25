pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::json;
use shared_kernel::{RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::CARD_ACCOUNT_GONE;
use crate::application::usecases::account::name_in_use;
use crate::application::usecases::{Repositories, invalid};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::card::Card;
use crate::enterprise::value_objects::account_kind::AccountKind;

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
