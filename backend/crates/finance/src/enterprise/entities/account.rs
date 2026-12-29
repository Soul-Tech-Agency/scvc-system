use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::calendar::{check_not_future, format_date};
use crate::enterprise::value_objects::card_number::{ACCOUNT_NAME_REFUSED, check_no_card_number};
use crate::enterprise::value_objects::text::{ACCOUNT_NUMBER, BANK_CODE, BRANCH, NAME};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankDetails {
    bank_code: String,
    branch: String,
    number: String,
}

impl BankDetails {
    pub fn new(bank_code: &str, branch: &str, number: &str) -> Result<Self, DomainError> {
        Ok(Self {
            bank_code: BANK_CODE.required(bank_code)?,
            branch: BRANCH.required(branch)?,
            number: ACCOUNT_NUMBER.required(number)?,
        })
    }

    pub fn bank_code(&self) -> &str {
        &self.bank_code
    }

    pub fn branch(&self) -> &str {
        &self.branch
    }

    pub fn number(&self) -> &str {
        &self.number
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    id: Uuid,
    company_id: Uuid,
    name: String,
    kind: AccountKind,
    bank: Option<BankDetails>,
    opening_balance: i64,
    opening_on: NaiveDate,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    restored_at: Option<DateTime<Utc>>,
}

pub struct AccountRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub kind: AccountKind,
    pub bank: Option<BankDetails>,
    pub opening_balance: i64,
    pub opening_on: NaiveDate,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub restored_at: Option<DateTime<Utc>>,
}

fn check_bank(kind: AccountKind, bank: Option<&BankDetails>) -> Result<(), DomainError> {
    match (kind, bank) {
        (AccountKind::Bank, None) => Err(DomainError::Invalid {
            field: "bank",
            message: "Informe o banco, a agência e o número da conta.".to_string(),
        }),
        (AccountKind::Cash, Some(_)) => Err(DomainError::Invalid {
            field: "bank",
            message: "Uma conta caixa não tem dados de banco.".to_string(),
        }),
        (AccountKind::Card, Some(_)) => Err(DomainError::Invalid {
            field: "bank",
            message: "Cartão não tem banco, agência e número.".to_string(),
        }),
        _ => Ok(()),
    }
}

impl Account {
    pub fn new(
        company_id: Uuid,
        name: &str,
        kind: AccountKind,
        bank: Option<BankDetails>,
        opening_balance: i64,
        opening_on: NaiveDate,
    ) -> Result<Self, DomainError> {
        let name = NAME.required(name)?;
        check_no_card_number(NAME.field, &name, ACCOUNT_NAME_REFUSED)?;
        check_bank(kind, bank.as_ref())?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            name,
            kind,
            bank,
            opening_balance,
            opening_on,
            version: 0,
            created_at: Utc::now(),
            deleted_at: None,
            restored_at: None,
        })
    }

    pub fn restore(record: AccountRecord) -> Result<Self, DomainError> {
        check_bank(record.kind, record.bank.as_ref())?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            name: NAME.required(&record.name)?,
            kind: record.kind,
            bank: record.bank,
            opening_balance: record.opening_balance,
            opening_on: record.opening_on,
            version: record.version,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
            restored_at: record.restored_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn kind(&self) -> AccountKind {
        self.kind
    }

    pub fn bank(&self) -> Option<&BankDetails> {
        self.bank.as_ref()
    }

    pub fn opening_balance(&self) -> i64 {
        self.opening_balance
    }

    pub fn opening_on(&self) -> NaiveDate {
        self.opening_on
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    #[cfg(test)]
    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn restored_at(&self) -> Option<DateTime<Utc>> {
        self.restored_at
    }

    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        let name = NAME.required(name)?;
        check_no_card_number(NAME.field, &name, ACCOUNT_NAME_REFUSED)?;
        self.name = name;
        Ok(())
    }

    pub fn reshape(
        &mut self,
        kind: AccountKind,
        bank: Option<BankDetails>,
        opening_balance: i64,
        opening_on: NaiveDate,
    ) -> Result<(), DomainError> {
        check_bank(kind, bank.as_ref())?;
        self.kind = kind;
        self.bank = bank;
        self.opening_balance = opening_balance;
        self.opening_on = opening_on;
        Ok(())
    }

    pub fn check_kind_kept(&self, kind: AccountKind) -> Result<(), DomainError> {
        if kind != self.kind {
            return Err(DomainError::Rule {
                code: "account_has_transactions",
                message: "O tipo da conta não pode mudar depois do primeiro lançamento."
                    .to_string(),
            });
        }
        Ok(())
    }

    pub fn check_opening_before(
        &self,
        before: &Account,
        first_transaction_on: Option<NaiveDate>,
    ) -> Result<(), DomainError> {
        if let Some(first) = first_transaction_on
            && self.opening_on != before.opening_on
            && self.opening_on > first
        {
            return Err(DomainError::Rule {
                code: "account_has_transactions",
                message: format!(
                    "A data de abertura não pode ficar depois do primeiro lançamento ({}).",
                    format_date(first)
                ),
            });
        }
        Ok(())
    }

    pub fn check_balance_kept(&self, moves_balance: bool) -> Result<(), DomainError> {
        if self.is_removed() && moves_balance {
            return Err(DomainError::Invalid {
                field: "account_id",
                message: format!(
                    "A conta {} foi removida. Para mudar o valor ou a conta, restaure a conta antes.",
                    self.name
                ),
            });
        }
        Ok(())
    }

    /// Undoing an entry changes the balance, which a removed account keeps until it is restored.
    pub fn check_undo(&self) -> Result<(), DomainError> {
        if self.is_removed() {
            return Err(DomainError::Invalid {
                field: "account_id",
                message: format!(
                    "A conta {} foi removida. Para desfazer este lançamento, restaure a conta antes.",
                    self.name
                ),
            });
        }
        Ok(())
    }

    pub fn check_date(&self, date: NaiveDate, field: &'static str) -> Result<(), DomainError> {
        if date < self.opening_on {
            return Err(DomainError::Invalid {
                field,
                message: format!(
                    "A data não pode ser antes da abertura da conta ({}).",
                    format_date(self.opening_on)
                ),
            });
        }
        check_not_future(date, field)
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }

    pub fn bring_back(&mut self) {
        self.deleted_at = None;
        self.restored_at = Some(Utc::now());
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::enterprise::value_objects::calendar::{AFTER_TODAY, today};

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn bank() -> BankDetails {
        BankDetails::new("001", "1234-5", "98765-0").unwrap()
    }

    #[test]
    fn a_card_takes_no_bank_details_and_may_open_negative() {
        let new = |bank| {
            Account::new(
                Uuid::now_v7(),
                "Cartão Visa",
                AccountKind::Card,
                bank,
                -1_000,
                date("2026-01-01"),
            )
        };

        let card = new(None).unwrap();
        assert_eq!(card.kind(), AccountKind::Card);
        assert!(card.bank().is_none());
        match new(Some(bank())) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "bank");
                assert_eq!(message, "Cartão não tem banco, agência e número.");
            }
            other => panic!("expected invalid bank, got {other:?}"),
        }
    }

    #[test]
    fn after_the_first_transaction_the_kind_stays_and_the_opening_moves_up_to_it() {
        let before = Account::new(
            Uuid::now_v7(),
            "Sicredi PJ",
            AccountKind::Cash,
            None,
            81_200_000,
            date("2026-01-01"),
        )
        .unwrap();
        let first = Some(date("2026-10-10"));
        let reshaped = |kind, bank, balance, opening_on| {
            let mut account = before.clone();
            account.reshape(kind, bank, balance, opening_on).unwrap();
            account
        };

        let balance = reshaped(AccountKind::Cash, None, 43_700, date("2026-01-01"));
        assert!(balance.check_opening_before(&before, first).is_ok());
        assert!(
            reshaped(AccountKind::Cash, None, -1, date("2026-10-10"))
                .check_opening_before(&before, first)
                .is_ok()
        );
        match reshaped(AccountKind::Cash, None, 0, date("2026-10-11"))
            .check_opening_before(&before, first)
        {
            Err(DomainError::Rule { code, message }) => {
                assert_eq!(code, "account_has_transactions");
                assert_eq!(
                    message,
                    "A data de abertura não pode ficar depois do primeiro lançamento (10/10/2026)."
                );
            }
            other => panic!("expected account_has_transactions, got {other:?}"),
        }
        assert!(
            reshaped(AccountKind::Cash, None, 0, date("2027-01-01"))
                .check_opening_before(&before, None)
                .is_ok()
        );
        assert!(before.check_kind_kept(AccountKind::Cash).is_ok());
        match before.check_kind_kept(AccountKind::Bank) {
            Err(DomainError::Rule { code, message }) => {
                assert_eq!(code, "account_has_transactions");
                assert_eq!(
                    message,
                    "O tipo da conta não pode mudar depois do primeiro lançamento."
                );
            }
            other => panic!("expected account_has_transactions, got {other:?}"),
        }
    }

    #[test]
    fn a_removed_account_keeps_its_balance_through_corrections() {
        let mut account = Account::new(
            Uuid::now_v7(),
            "Caixa",
            AccountKind::Cash,
            None,
            0,
            date("2026-01-01"),
        )
        .unwrap();
        assert!(account.check_balance_kept(true).is_ok());

        account.remove();
        assert!(account.check_balance_kept(false).is_ok());
        match account.check_balance_kept(true) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "account_id");
                assert_eq!(
                    message,
                    "A conta Caixa foi removida. Para mudar o valor ou a conta, restaure a conta antes."
                );
            }
            other => panic!("expected invalid account_id, got {other:?}"),
        }
    }

    #[test]
    fn a_bank_account_needs_its_bank_details() {
        let account = Account::new(
            Uuid::now_v7(),
            " Banco do Brasil ",
            AccountKind::Bank,
            Some(bank()),
            -5_000,
            date("2026-01-01"),
        )
        .unwrap();

        assert_eq!(account.name(), "Banco do Brasil");
        assert_eq!(account.bank().unwrap().bank_code(), "001");
        assert_eq!(account.opening_balance(), -5_000);
        assert!(matches!(
            Account::new(
                Uuid::now_v7(),
                "Banco",
                AccountKind::Bank,
                None,
                0,
                date("2026-01-01")
            ),
            Err(DomainError::Invalid { field: "bank", .. })
        ));
    }

    #[test]
    fn a_cash_account_has_no_bank_details() {
        assert!(matches!(
            Account::new(
                Uuid::now_v7(),
                "Caixa",
                AccountKind::Cash,
                Some(bank()),
                0,
                date("2026-01-01")
            ),
            Err(DomainError::Invalid { field: "bank", .. })
        ));
    }

    #[test]
    fn every_bank_detail_is_required() {
        assert!(matches!(
            BankDetails::new(" ", "1", "2"),
            Err(DomainError::Invalid {
                field: "bank.bank_code",
                ..
            })
        ));
        assert!(matches!(
            BankDetails::new("001", "", "2"),
            Err(DomainError::Invalid {
                field: "bank.branch",
                ..
            })
        ));
        assert!(matches!(
            BankDetails::new("001", "1", "\u{7}"),
            Err(DomainError::Invalid {
                field: "bank.number",
                ..
            })
        ));
    }

    #[test]
    fn no_date_before_the_opening() {
        let account = Account::new(
            Uuid::now_v7(),
            "Caixa",
            AccountKind::Cash,
            None,
            0,
            date("2026-01-10"),
        )
        .unwrap();

        assert!(
            account
                .check_date(date("2026-01-10"), "occurred_on")
                .is_ok()
        );
        match account.check_date(date("2026-01-09"), "occurred_on") {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "occurred_on");
                assert!(message.contains("10/01/2026"));
            }
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn no_date_after_today() {
        let account = Account::new(
            Uuid::now_v7(),
            "Caixa",
            AccountKind::Cash,
            None,
            0,
            date("2026-01-10"),
        )
        .unwrap();

        assert!(account.check_date(today(), "settled_on").is_ok());
        match account.check_date(today() + Duration::days(1), "settled_on") {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "settled_on");
                assert_eq!(message, AFTER_TODAY);
            }
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn reshaping_keeps_the_bank_rule() {
        let mut account = Account::new(
            Uuid::now_v7(),
            "Caixa",
            AccountKind::Cash,
            None,
            0,
            date("2026-01-10"),
        )
        .unwrap();

        assert!(
            account
                .reshape(AccountKind::Bank, None, 0, date("2026-01-10"))
                .is_err()
        );
        account
            .reshape(AccountKind::Bank, Some(bank()), 100, date("2026-01-01"))
            .unwrap();
        assert_eq!(account.kind(), AccountKind::Bank);
        assert_eq!(account.opening_balance(), 100);
    }
}
