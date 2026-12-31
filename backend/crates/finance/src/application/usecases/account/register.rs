use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};

use super::{BankInput, NAME_IN_USE, PERSONAL_FIELDS, account_json, name_in_use};
use crate::application::repositories::traits::account_repository::{AccountCloseView, AccountView};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::card::CREDIT_CARDS_OFFERED;
use crate::application::usecases::{Repositories, conflict, invalid, period_lock};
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
        capped_money("opening_balance", request.opening_balance)?;

        let kind = request.kind.parse::<AccountKind>()?;
        if kind == AccountKind::Card && CREDIT_CARDS_OFFERED {
            return Err(invalid(
                "kind",
                "Cadastre o cartão em Contas e caixa, no botão Novo cartão.",
            ));
        }
        let account = Account::new(
            actor.company_id(),
            &request.name,
            kind,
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
                .after(account_json(&account))
                .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        changes.accounts.push(Stored::New(account.clone()));
        period_lock::commit_opening(
            &self.repositories,
            actor.company_id(),
            None,
            account.opening_on(),
            changes,
        )
        .await
        .map_err(name_in_use)?;

        Ok(RegisterAccountResponse {
            data: AccountView {
                balance: account.opening_balance(),
                has_transactions: false,
                has_bills: false,
                close: AccountCloseView::default_for(account.kind()),
                account,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, personal_values};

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
    async fn ac_15_registers_a_card_without_bank_details_and_refuses_them() {
        let kit = Kit::new();
        let usecase = RegisterAccountUseCase::new(kit.repositories.clone());

        let view = usecase
            .handle(
                &kit.member(&["account:create"]),
                RegisterAccountRequest {
                    opening_balance: -80_000,
                    ..request("Cartão Visa", "card", None)
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(view.account.kind(), AccountKind::Card);
        assert!(view.account.bank().is_none());
        assert_eq!(view.balance, -80_000);

        match usecase
            .handle(&kit.owner(), request("Cartão Elo", "card", Some(bank())))
            .await
        {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "bank");
                assert_eq!(message, "Cartão não tem banco, agência e número.");
            }
            Err(other) => panic!("expected invalid bank, got {other:?}"),
            Ok(_) => panic!("expected invalid bank"),
        }
        assert_eq!(kit.store.state().accounts.len(), 1);
    }

    #[tokio::test]
    async fn a_card_name_is_unique_among_the_live_accounts_of_the_company() {
        let kit = Kit::new();
        kit.account("Cartão Visa", 0);

        assert!(matches!(
            RegisterAccountUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), request("Cartão Visa", "card", None))
                .await,
            Err(UseCaseError::Conflict {
                code: "account_name_in_use",
                ..
            })
        ));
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

    #[tokio::test]
    async fn the_audit_marks_the_name_and_the_bank_details_as_personal() {
        let kit = Kit::new();

        RegisterAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                request("Banco do Brasil", "bank", Some(bank())),
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(
            action.personal_fields,
            ["/name", "/bank/bank_code", "/bank/branch", "/bank/number"]
        );
        assert_eq!(
            personal_values(action),
            ["Banco do Brasil", "001", "1234", "98765-0"]
        );
        assert!(action.subject_ids.is_empty());
    }
}
