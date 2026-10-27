use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{BankInput, NAME_IN_USE, PERSONAL_FIELDS, account_json};
use crate::application::repositories::traits::account_repository::AccountView;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Repositories, conflict, rule};
use crate::enterprise::value_objects::account_kind::AccountKind;

pub struct UpdateAccountRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub kind: Option<String>,
    pub bank: Option<Option<BankInput>>,
    pub opening_balance: Option<i64>,
    pub opening_on: Option<NaiveDate>,
}

pub struct UpdateAccountResponse {
    pub data: AccountView,
}

pub struct UpdateAccountUseCase {
    repositories: Repositories,
}

impl UpdateAccountUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateAccountRequest,
    ) -> Result<UpdateAccountResponse, UseCaseError> {
        actor.require("account:update")?;
        request
            .opening_balance
            .map(|balance| capped_money("opening_balance", balance))
            .transpose()?;

        let view = self
            .repositories
            .accounts
            .view(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        let mut account = view.account.clone();

        if let Some(name) = &request.name {
            account.rename(name)?;
            if account.name() != view.account.name()
                && self
                    .repositories
                    .accounts
                    .name_taken(actor.company_id(), account.name(), Some(account.id()))
                    .await?
            {
                return Err(conflict("account_name_in_use", NAME_IN_USE));
            }
        }
        let kind = match &request.kind {
            Some(kind) => kind.parse::<AccountKind>()?,
            None => account.kind(),
        };
        let bank = match &request.bank {
            Some(bank) => bank.as_ref().map(BankInput::details).transpose()?,
            None => account.bank().cloned(),
        };
        let opening_balance = request.opening_balance.unwrap_or(account.opening_balance());
        let opening_on = request.opening_on.unwrap_or(account.opening_on());
        let reshaped = kind != account.kind()
            || opening_balance != account.opening_balance()
            || opening_on != account.opening_on();
        if reshaped && view.has_transactions {
            return Err(rule(
                "account_has_transactions",
                "O tipo, o saldo inicial e a data de abertura não podem mudar depois do primeiro lançamento.",
            ));
        }
        account.reshape(kind, bank, opening_balance, opening_on)?;
        if account == view.account {
            return Ok(UpdateAccountResponse { data: view });
        }

        let action = ActionPerformed::new(actor, "finance.account.update", "account", account.id())
            .before(account_json(&view.account))
            .after(account_json(&account))
            .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        changes.accounts.push(Stored::Changed(account.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(UpdateAccountResponse {
            data: AccountView {
                balance: view.balance - view.account.opening_balance() + account.opening_balance(),
                has_transactions: view.has_transactions,
                account,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal, date};
    use crate::enterprise::value_objects::cash_direction::CashDirection;

    fn request(id: Uuid) -> UpdateAccountRequest {
        UpdateAccountRequest {
            id,
            name: None,
            kind: None,
            bank: None,
            opening_balance: None,
            opening_on: None,
        }
    }

    #[tokio::test]
    async fn renames_and_turns_a_cash_account_into_a_bank_one_before_any_transaction() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);

        let view = UpdateAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["account:update"]),
                UpdateAccountRequest {
                    name: Some("Sicredi".to_string()),
                    kind: Some("bank".to_string()),
                    bank: Some(Some(BankInput {
                        bank_code: "748".to_string(),
                        branch: "0101".to_string(),
                        number: "12345-6".to_string(),
                    })),
                    opening_balance: Some(5_000),
                    opening_on: Some(date("2026-02-01")),
                    ..request(account.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.account.name(), "Sicredi");
        assert_eq!(view.account.kind(), AccountKind::Bank);
        assert_eq!(view.balance, 5_000);
        assert_eq!(kit.store.action_names(), ["finance.account.update"]);
    }

    #[tokio::test]
    async fn the_opening_is_locked_after_the_first_transaction_but_the_name_is_not() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        kit.manual_transaction(&account, CashDirection::In, 100, "2026-02-01");
        let usecase = UpdateAccountUseCase::new(kit.repositories.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateAccountRequest {
                        opening_balance: Some(1),
                        ..request(account.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "account_has_transactions",
                ..
            }))
        ));
        let view = usecase
            .handle(
                &kit.owner(),
                UpdateAccountRequest {
                    name: Some("Caixa da loja".to_string()),
                    ..request(account.id())
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(view.balance, 100);
    }

    #[tokio::test]
    async fn a_name_of_another_account_conflicts_and_nothing_changed_writes_nothing() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        kit.account("Sicredi", 0);
        let usecase = UpdateAccountUseCase::new(kit.repositories.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateAccountRequest {
                        name: Some("Sicredi".to_string()),
                        ..request(account.id())
                    }
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "account_name_in_use",
                ..
            })
        ));
        usecase
            .handle(
                &kit.owner(),
                UpdateAccountRequest {
                    name: Some("Caixa".to_string()),
                    ..request(account.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn requires_account_update_and_an_account_of_the_company() {
        let kit = Kit::new();
        let usecase = UpdateAccountUseCase::new(kit.repositories.clone());
        let other = Kit::new().account("Outra", 0);

        assert!(matches!(
            usecase
                .handle(&kit.member(&["account:read"]), request(other.id()))
                .await,
            Err(UseCaseError::Forbidden("account:update"))
        ));
        assert!(matches!(
            usecase.handle(&kit.owner(), request(other.id())).await,
            Err(UseCaseError::NotFound("account"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_name_and_the_bank_details_before_and_after() {
        let kit = Kit::new();
        let account = kit.bank_account("Banco do Brasil", 0);

        UpdateAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                UpdateAccountRequest {
                    name: Some("Sicredi".to_string()),
                    bank: Some(Some(BankInput {
                        bank_code: "748".to_string(),
                        branch: "0101".to_string(),
                        number: "12345-6".to_string(),
                    })),
                    ..request(account.id())
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_typed_text_is_personal(
            action,
            &[
                "Banco do Brasil",
                "001",
                "1234",
                "98765-0",
                "Sicredi",
                "748",
                "0101",
                "12345-6",
            ],
        );
        assert!(action.subject_ids.is_empty());
    }

    #[tokio::test]
    async fn the_audit_marks_the_bank_details_a_cash_account_gains() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);

        UpdateAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                UpdateAccountRequest {
                    kind: Some("bank".to_string()),
                    bank: Some(Some(BankInput {
                        bank_code: "748".to_string(),
                        branch: "0101".to_string(),
                        number: "12345-6".to_string(),
                    })),
                    ..request(account.id())
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.before.as_ref().unwrap()["bank"].is_null());
        assert_typed_text_is_personal(action, &["Caixa", "748", "0101", "12345-6"]);
    }

    #[tokio::test]
    async fn the_audit_marks_the_bank_details_a_bank_account_loses() {
        let kit = Kit::new();
        let account = kit.bank_account("Banco do Brasil", 0);

        UpdateAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                UpdateAccountRequest {
                    kind: Some("cash".to_string()),
                    bank: Some(None),
                    ..request(account.id())
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.after.as_ref().unwrap()["bank"].is_null());
        assert_typed_text_is_personal(action, &["Banco do Brasil", "001", "1234", "98765-0"]);
    }
}
