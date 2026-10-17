use std::str::FromStr;

use shared_kernel::DomainError;

use super::{invalid, required};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BankAccountKind {
    Checking,
    Savings,
}

impl BankAccountKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            BankAccountKind::Checking => "checking",
            BankAccountKind::Savings => "savings",
        }
    }
}

impl FromStr for BankAccountKind {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "checking" => Ok(BankAccountKind::Checking),
            "savings" => Ok(BankAccountKind::Savings),
            _ => Err(invalid("account_kind", "Tipo de conta inválido.")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankAccount {
    bank_code: String,
    branch: String,
    number: String,
    kind: BankAccountKind,
}

impl BankAccount {
    pub fn new(
        bank_code: &str,
        branch: &str,
        number: &str,
        kind: BankAccountKind,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            bank_code: required(
                bank_code,
                "bank_code",
                "O código do banco",
                "Informe o código do banco.",
            )?,
            branch: required(branch, "branch", "A agência", "Informe a agência.")?,
            number: required(
                number,
                "number",
                "O número da conta",
                "Informe o número da conta, com o dígito.",
            )?,
            kind,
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

    pub fn kind(&self) -> BankAccountKind {
        self.kind
    }

    pub fn same_account(&self, other: &BankAccount) -> bool {
        self.bank_code == other.bank_code
            && self.branch == other.branch
            && self.number == other.number
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field_of(result: Result<BankAccount, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected an invalid bank account, got {other:?}"),
        }
    }

    #[test]
    fn keeps_the_fields_trimmed_and_as_typed() {
        let account =
            BankAccount::new(" 001 ", " 1234-5 ", " 12345-6 ", BankAccountKind::Checking).unwrap();

        assert_eq!(account.bank_code(), "001");
        assert_eq!(account.branch(), "1234-5");
        assert_eq!(account.number(), "12345-6");
        assert_eq!(account.kind(), BankAccountKind::Checking);
    }

    #[test]
    fn each_missing_field_is_refused_on_its_own_name() {
        let kind = BankAccountKind::Savings;
        assert_eq!(
            field_of(BankAccount::new("", "1234", "1", kind)),
            "bank_code"
        );
        assert_eq!(field_of(BankAccount::new("001", " ", "1", kind)), "branch");
        assert_eq!(
            field_of(BankAccount::new("001", "1234", "", kind)),
            "number"
        );
    }

    #[test]
    fn a_field_with_a_control_character_or_too_long_is_refused() {
        let kind = BankAccountKind::Savings;
        assert_eq!(
            field_of(BankAccount::new("0\u{0}1", "1234", "1", kind)),
            "bank_code"
        );
        assert_eq!(
            field_of(BankAccount::new("001", &"1".repeat(201), "1", kind)),
            "branch"
        );
    }

    #[test]
    fn the_same_account_ignores_the_kind() {
        let checking = BankAccount::new("001", "1234", "1-0", BankAccountKind::Checking).unwrap();
        let savings = BankAccount::new("001", "1234", "1-0", BankAccountKind::Savings).unwrap();
        let other = BankAccount::new("001", "1234", "2-0", BankAccountKind::Checking).unwrap();

        assert!(checking.same_account(&savings));
        assert!(!checking.same_account(&other));
    }

    #[test]
    fn the_kind_round_trips_through_its_text() {
        for kind in [BankAccountKind::Checking, BankAccountKind::Savings] {
            assert_eq!(kind.as_str().parse::<BankAccountKind>().unwrap(), kind);
        }
        assert_eq!(BankAccountKind::Checking.as_str(), "checking");
        assert_eq!(BankAccountKind::Savings.as_str(), "savings");
        assert!("current".parse::<BankAccountKind>().is_err());
    }
}
