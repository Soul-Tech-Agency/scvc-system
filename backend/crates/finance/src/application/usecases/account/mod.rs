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
use shared_kernel::DomainError;

use crate::enterprise::entities::account::{Account, BankDetails};

pub const NAME_IN_USE: &str = "Já existe uma conta com este nome nesta companhia.";

pub const PERSONAL_FIELDS: [&str; 4] = ["/name", "/bank/bank_code", "/bank/branch", "/bank/number"];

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
