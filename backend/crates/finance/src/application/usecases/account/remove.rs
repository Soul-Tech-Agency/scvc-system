use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, account_json, check_without_card, has_card};
use crate::application::repositories::traits::account_repository::AccountView;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::card::account_of_card;
use crate::application::usecases::period_close::require_owner_user;
use crate::application::usecases::{Repositories, rule};
use crate::enterprise::value_objects::calendar::format_month;

pub struct RemoveAccountRequest {
    pub id: Uuid,
    pub confirm_closed_months: bool,
}

pub struct RemoveAccountResponse {
    pub data: AccountView,
}

pub struct RemoveAccountUseCase {
    repositories: Repositories,
}

impl RemoveAccountUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveAccountRequest,
    ) -> Result<RemoveAccountResponse, UseCaseError> {
        actor.require("account:delete")?;

        let view = self
            .repositories
            .accounts
            .view(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        if view.has_bills {
            return Err(account_of_card());
        }
        if view.balance != 0 {
            return Err(rule(
                "account_has_balance",
                "A conta ainda tem saldo. Zere o saldo antes de remover.",
            ));
        }
        check_without_card(&self.repositories, actor.company_id(), request.id, false).await?;
        if let Some(month) = view.close.last_closed_month
            && !(request.confirm_closed_months && require_owner_user(actor).is_ok())
        {
            return Err(rule(
                "account_has_closed_months",
                &format!(
                    "Esta conta tem meses fechados até {}. Só um dono pode removê-la, confirmando.",
                    format_month(month)
                ),
            ));
        }
        let mut account = view.account.clone();
        account.remove();

        let action = ActionPerformed::new(actor, "finance.account.remove", "account", account.id())
            .before(account_json(&view.account))
            .after(account_json(&account))
            .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        changes.accounts.push(Stored::Changed(account.clone()));
        if let Err(error) = self.repositories.unit_of_work.commit(changes).await {
            return Err(has_card(
                &self.repositories,
                actor.company_id(),
                request.id,
                error.into(),
            )
            .await);
        }

        Ok(RemoveAccountResponse {
            data: AccountView { account, ..view },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal};
    use crate::enterprise::value_objects::cash_direction::CashDirection;

    #[tokio::test]
    async fn removes_an_account_with_a_zero_balance() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        kit.manual_transaction(&account, CashDirection::In, 100, "2026-02-01");
        kit.manual_transaction(&account, CashDirection::Out, 100, "2026-02-02");

        let view = RemoveAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["account:delete"]),
                RemoveAccountRequest {
                    id: account.id(),
                    confirm_closed_months: false,
                },
            )
            .await
            .unwrap()
            .data;

        assert!(view.account.is_removed());
        assert!(kit.store.state().accounts[0].is_removed());
    }

    #[tokio::test]
    async fn rejects_an_account_with_a_balance() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 1);

        assert!(matches!(
            RemoveAccountUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.owner(),
                    RemoveAccountRequest {
                        id: account.id(),
                        confirm_closed_months: false
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "account_has_balance",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_an_owner_who_confirms_removes_an_account_with_closed_months() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let month = chrono::NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
        kit.store
            .close_period(account.company_id(), account.id(), month);
        let remove = RemoveAccountUseCase::new(kit.repositories.clone());

        for (actor, confirm_closed_months) in [
            (kit.owner(), false),
            (kit.member(&["account:delete"]), true),
        ] {
            let request = RemoveAccountRequest {
                id: account.id(),
                confirm_closed_months,
            };
            assert!(matches!(
                remove.handle(&actor, request).await,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "account_has_closed_months",
                    ..
                }))
            ));
        }
        assert!(!kit.store.state().accounts[0].is_removed());

        let request = RemoveAccountRequest {
            id: account.id(),
            confirm_closed_months: true,
        };
        assert!(remove.handle(&kit.owner(), request).await.is_ok());
    }

    #[tokio::test]
    async fn requires_account_delete() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);

        assert!(matches!(
            RemoveAccountUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["account:update"]),
                    RemoveAccountRequest {
                        id: account.id(),
                        confirm_closed_months: false
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("account:delete"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_name_and_the_bank_details_before_and_after() {
        let kit = Kit::new();
        let account = kit.bank_account("Banco do Brasil", 0);

        RemoveAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                RemoveAccountRequest {
                    id: account.id(),
                    confirm_closed_months: false,
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.before.is_some() && action.after.is_some());
        assert_typed_text_is_personal(action, &["Banco do Brasil", "001", "1234", "98765-0"]);
        assert!(action.subject_ids.is_empty());
    }
}
