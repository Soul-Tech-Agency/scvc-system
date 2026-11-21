pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod purge;
pub(crate) mod register;
pub(crate) mod remove;
pub(crate) mod transfer;
pub(crate) mod update;

use chrono::NaiveDate;
use shared_kernel::DomainError;

use crate::enterprise::entities::{AccountDraft, BankDetails};
use crate::enterprise::value_objects::AccountKind;

pub(crate) struct BankFields {
    pub(crate) bank_code: String,
    pub(crate) branch: String,
    pub(crate) number: String,
}

pub(crate) fn draft(
    name: String,
    kind: &str,
    bank: Option<BankFields>,
    opening_balance: i64,
    opening_on: NaiveDate,
) -> Result<AccountDraft, DomainError> {
    Ok(AccountDraft {
        name,
        kind: AccountKind::parse(kind)?,
        bank: bank
            .map(|b| BankDetails::new(&b.bank_code, &b.branch, &b.number))
            .transpose()?,
        opening_balance,
        opening_on,
    })
}
