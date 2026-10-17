use std::str::FromStr;

use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountChange {
    Added,
    Updated,
}

impl AccountChange {
    pub fn action(&self) -> &'static str {
        match self {
            AccountChange::Added => "cadastrou",
            AccountChange::Updated => "alterou",
        }
    }

    pub fn done(&self) -> &'static str {
        match self {
            AccountChange::Added => "cadastrada",
            AccountChange::Updated => "alterada",
        }
    }
}

impl FromStr for AccountChange {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "added" => Ok(AccountChange::Added),
            "updated" => Ok(AccountChange::Updated),
            _ => Err(DomainError::Invalid {
                field: "change",
                message: "Alteração da forma de pagamento inválida.".to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_added_account_was_registered() {
        let change: AccountChange = "added".parse().unwrap();

        assert_eq!(change, AccountChange::Added);
        assert_eq!(change.action(), "cadastrou");
        assert_eq!(change.done(), "cadastrada");
    }

    #[test]
    fn an_updated_account_was_changed() {
        let change: AccountChange = "updated".parse().unwrap();

        assert_eq!(change, AccountChange::Updated);
        assert_eq!(change.action(), "alterou");
        assert_eq!(change.done(), "alterada");
    }

    #[test]
    fn rejects_any_other_change() {
        for value in ["", "removed", "Added", "updated "] {
            assert!(matches!(
                value.parse::<AccountChange>(),
                Err(DomainError::Invalid {
                    field: "change",
                    ..
                })
            ));
        }
    }
}
