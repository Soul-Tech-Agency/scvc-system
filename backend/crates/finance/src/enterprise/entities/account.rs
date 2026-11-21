use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::{required_text, within};
use crate::enterprise::value_objects::AccountKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BankDetails {
    bank_code: String,
    branch: String,
    number: String,
}

impl BankDetails {
    pub(crate) fn new(bank_code: &str, branch: &str, number: &str) -> Result<Self, DomainError> {
        Ok(Self {
            bank_code: required_text("bank_code", bank_code)?,
            branch: required_text("branch", branch)?,
            number: required_text("number", number)?,
        })
    }

    pub(crate) fn bank_code(&self) -> &str {
        &self.bank_code
    }

    pub(crate) fn branch(&self) -> &str {
        &self.branch
    }

    pub(crate) fn number(&self) -> &str {
        &self.number
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AccountDraft {
    pub(crate) name: String,
    pub(crate) kind: AccountKind,
    pub(crate) bank: Option<BankDetails>,
    pub(crate) opening_balance: i64,
    pub(crate) opening_on: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Account {
    id: Uuid,
    company_id: Uuid,
    name: String,
    kind: AccountKind,
    bank: Option<BankDetails>,
    opening_balance: i64,
    opening_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

fn validated(draft: AccountDraft) -> Result<AccountDraft, DomainError> {
    let name = required_text("name", &draft.name)?;
    match (draft.kind, &draft.bank) {
        (AccountKind::Bank, None) => {
            return Err(DomainError::invalid(
                "bank",
                "Informe banco, agência e número da conta.",
            ));
        }
        (AccountKind::Cash, Some(_)) => {
            return Err(DomainError::invalid(
                "bank",
                "Um caixa não tem dados bancários.",
            ));
        }
        _ => {}
    }
    within("opening_balance", draft.opening_balance)?;
    Ok(AccountDraft { name, ..draft })
}

impl Account {
    pub(crate) fn new(
        company_id: Uuid,
        draft: AccountDraft,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Self::restore(Uuid::now_v7(), company_id, draft, now, None)
    }

    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        draft: AccountDraft,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        let draft = validated(draft)?;
        Ok(Self {
            id,
            company_id,
            name: draft.name,
            kind: draft.kind,
            bank: draft.bank,
            opening_balance: draft.opening_balance,
            opening_on: draft.opening_on,
            created_at,
            deleted_at,
        })
    }

    pub(crate) fn update(&mut self, draft: AccountDraft) -> Result<(), DomainError> {
        let draft = validated(draft)?;
        self.name = draft.name;
        self.kind = draft.kind;
        self.bank = draft.bank;
        self.opening_balance = draft.opening_balance;
        self.opening_on = draft.opening_on;
        Ok(())
    }

    pub(crate) fn draft(&self) -> AccountDraft {
        AccountDraft {
            name: self.name.clone(),
            kind: self.kind,
            bank: self.bank.clone(),
            opening_balance: self.opening_balance,
            opening_on: self.opening_on,
        }
    }

    pub(crate) fn opening_changed(&self, draft: &AccountDraft) -> bool {
        self.kind != draft.kind
            || self.opening_balance != draft.opening_balance
            || self.opening_on != draft.opening_on
    }

    pub(crate) fn remove(&mut self, now: DateTime<Utc>) {
        self.deleted_at = Some(now);
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn kind(&self) -> AccountKind {
        self.kind
    }

    pub(crate) fn bank(&self) -> Option<&BankDetails> {
        self.bank.as_ref()
    }

    pub(crate) fn opening_balance(&self) -> i64 {
        self.opening_balance
    }

    pub(crate) fn opening_on(&self) -> NaiveDate {
        self.opening_on
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::enterprise::entities::tests::date;

    pub(crate) fn cash(company_id: Uuid, name: &str) -> Account {
        Account::new(
            company_id,
            AccountDraft {
                name: name.into(),
                kind: AccountKind::Cash,
                bank: None,
                opening_balance: 0,
                opening_on: date("2026-01-01"),
            },
            Utc::now(),
        )
        .unwrap()
    }

    #[test]
    fn a_bank_account_needs_bank_details_and_a_cash_none() {
        let draft = |kind, bank| AccountDraft {
            name: " Banco do Brasil ".into(),
            kind,
            bank,
            opening_balance: -500,
            opening_on: date("2026-01-01"),
        };
        let details = BankDetails::new("001", "1234", "56789-0").ok();

        let bank = Account::new(
            Uuid::now_v7(),
            draft(AccountKind::Bank, details.clone()),
            Utc::now(),
        );
        assert_eq!(
            bank.as_ref().map(|a| a.name()).ok(),
            Some("Banco do Brasil")
        );
        assert!(Account::new(Uuid::now_v7(), draft(AccountKind::Bank, None), Utc::now()).is_err());
        assert!(
            Account::new(
                Uuid::now_v7(),
                draft(AccountKind::Cash, details),
                Utc::now()
            )
            .is_err()
        );
        assert!(BankDetails::new("001", " ", "1").is_err());
    }

    #[test]
    fn tells_when_the_opening_changes() {
        let account = cash(Uuid::now_v7(), "Caixa");
        let mut draft = account.draft();
        assert!(!account.opening_changed(&draft));
        draft.opening_balance = 10;
        assert!(account.opening_changed(&draft));
    }
}
