pub mod get;
pub mod list;
pub mod list_removed;
pub mod purge;
pub mod register;
pub mod remove;
pub mod restore;
pub mod transfer;
pub mod update;

use serde_json::json;
use shared_kernel::{DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::{
    ACCOUNT_HAS_CARD, ACCOUNT_NAME_IN_USE,
};
use crate::application::usecases::card::CREDIT_CARDS_OFFERED;
use crate::application::usecases::{Repositories, conflict, invalid, rule};
use crate::enterprise::entities::account::{Account, BankDetails};
use crate::enterprise::value_objects::account_kind::AccountKind;

pub const NAME_IN_USE: &str = "Já existe uma conta ou um cartão com este nome nesta companhia.";

pub const PERSONAL_FIELDS: [&str; 4] = ["/name", "/bank/bank_code", "/bank/branch", "/bank/number"];

/// The card check of `cards_bank_account_fkey`, which an account's purge meets last.
const CARD_KEY: &str = "cards_bank_account_fkey";

pub fn name_in_use(error: UseCaseError) -> UseCaseError {
    match &error {
        UseCaseError::Repository(RepositoryError::Conflict(code))
            if code == ACCOUNT_NAME_IN_USE =>
        {
            conflict("account_name_in_use", NAME_IN_USE)
        }
        _ => error,
    }
}

/// ADR 0053: beside credit cards, no account becomes one of kind `card`; those of before stay.
pub fn check_new_kind(kind: AccountKind) -> Result<(), UseCaseError> {
    if kind == AccountKind::Card && CREDIT_CARDS_OFFERED {
        return Err(invalid(
            "kind",
            "Cadastre o cartão em Contas e caixa, no botão Novo cartão.",
        ));
    }
    Ok(())
}

const HAS_REMOVED_CARD: &str =
    "Esta conta tem um cartão removido ligado a ela e não pode ser apagada.";

/// ADR 0053 D2: the refusal of an account a card debits. With `any`, a removed card counts too.
pub async fn check_without_card(
    repositories: &Repositories,
    company_id: Uuid,
    account_id: Uuid,
    any: bool,
) -> Result<(), UseCaseError> {
    let on_account = |any| {
        repositories
            .cards
            .name_on_account(company_id, account_id, any)
    };
    if let Some(name) = on_account(false).await? {
        return Err(rule(
            "account_has_card",
            &format!("Esta conta está ligada ao cartão {name}. Troque a conta do cartão antes."),
        ));
    }
    if any && on_account(true).await?.is_some() {
        return Err(rule("account_has_card", HAS_REMOVED_CARD));
    }
    Ok(())
}

/// The same refusal when the card was registered between the check and the commit.
pub async fn has_card(
    repositories: &Repositories,
    company_id: Uuid,
    account_id: Uuid,
    error: UseCaseError,
) -> UseCaseError {
    let linked = matches!(
        &error,
        UseCaseError::Repository(RepositoryError::Conflict(code))
            if code == ACCOUNT_HAS_CARD || code == CARD_KEY
    );
    if !linked {
        return error;
    }
    match check_without_card(repositories, company_id, account_id, true).await {
        Err(refused) => refused,
        Ok(()) => error,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankInput {
    pub bank_code: String,
    pub branch: String,
    pub number: String,
}

impl BankInput {
    pub fn details(&self) -> Result<BankDetails, DomainError> {
        BankDetails::new(&self.bank_code, &self.branch, &self.number)
    }
}

pub fn account_json(account: &Account) -> serde_json::Value {
    json!({
        "id": account.id(),
        "company_id": account.company_id(),
        "name": account.name(),
        "kind": account.kind().as_str(),
        "bank": account.bank().map(|bank| json!({
            "bank_code": bank.bank_code(),
            "branch": bank.branch(),
            "number": bank.number(),
        })),
        "opening_balance": account.opening_balance(),
        "opening_on": account.opening_on(),
        "created_at": account.created_at(),
        "deleted_at": account.deleted_at(),
    })
}
