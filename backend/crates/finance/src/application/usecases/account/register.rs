use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{BankInput, NAME_IN_USE, account_json};
use crate::application::repositories::traits::account_repository::AccountView;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Repositories, conflict};
use crate::enterprise::entities::account::Account;
use crate::enterprise::value_objects::account_kind::AccountKind;

pub struct RegisterAccountRequest {
    pub name: String,
    pub kind: String,
    pub bank: Option<BankInput>,
    pub opening_balance: i64,
    pub opening_on: NaiveDate,
}

pub struct RegisterAccountResponse {
    pub data: AccountView,
}

pub struct RegisterAccountUseCase {
    repositories: Repositories,
}

impl RegisterAccountUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterAccountRequest,
    ) -> Result<RegisterAccountResponse, UseCaseError> {
        actor.require("account:create")?;

        let account = Account::new(
            actor.company_id(),
            &request.name,
            request.kind.parse::<AccountKind>()?,
            request.bank.as_ref().map(BankInput::details).transpose()?,
            request.opening_balance,
            request.opening_on,
        )?;
        if self
            .repositories
            .accounts
            .name_taken(actor.company_id(), account.name(), None)
            .await?
        {
            return Err(conflict("account_name_in_use", NAME_IN_USE));
        }

        let action =
            ActionPerformed::new(actor, "finance.account.register", "account", account.id())
                .after(account_json(&account));
        let mut changes = Changes::audited(action);
        changes.accounts.push(Stored::New(account.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(RegisterAccountResponse {
            data: AccountView {
                balance: account.opening_balance(),
                has_transactions: false,
                account,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};

    fn request(name: &str, kind: &str, bank: Option<BankInput>) -> RegisterAccountRequest {
        RegisterAccountRequest {
            name: name.to_string(),
            kind: kind.to_string(),
            bank,
            opening_balance: 150_000,
            opening_on: date("2026-01-01"),
        }
    }

    fn bank() -> BankInput {
        BankInput {
            bank_code: "001".to_string(),
            branch: "1234".to_string(),
            number: "98765-0".to_string(),
        }
    }

    #[tokio::test]
    async fn registers_a_bank_account_with_its_opening_balance() {
        let kit = Kit::new();

        let view = RegisterAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["account:create"]),
                request("Banco do Brasil", "bank", Some(bank())),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.balance, 150_000);
        assert_eq!(view.account.company_id(), kit.company_id);
        assert_eq!(kit.store.state().accounts.len(), 1);
        assert_eq!(kit.store.action_names(), ["finance.account.register"]);
    }

    #[tokio::test]
    async fn a_cash_account_takes_no_bank_details() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterAccountUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), request("Caixa", "cash", Some(bank())))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "bank",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn rejects_a_name_in_use_in_the_company_only() {
        let kit = Kit::new();
        kit.account("Caixa", 0);
        let other = Kit::new();

        assert!(matches!(
            RegisterAccountUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), request("Caixa", "cash", None))
                .await,
            Err(UseCaseError::Conflict {
                code: "account_name_in_use",
                ..
            })
        ));
        assert!(
            RegisterAccountUseCase::new(other.repositories.clone())
                .handle(&other.owner(), request("Caixa", "cash", None))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn requires_account_create() {
        let kit = Kit::new();

        assert!(matches!(
            RegisterAccountUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["account:read"]),
                    request("Caixa", "cash", None)
                )
                .await,
            Err(UseCaseError::Forbidden("account:create"))
        ));
    }
}
