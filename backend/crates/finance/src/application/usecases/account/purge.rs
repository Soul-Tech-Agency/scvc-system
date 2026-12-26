use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, account_json, check_without_card, has_card};
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::card::account_of_card;
use crate::application::usecases::{Repositories, rule};
use crate::enterprise::entities::account::Account;

pub struct PurgeAccountRequest {
    pub id: Uuid,
}

pub struct PurgeAccountResponse {
    pub data: Account,
}

pub struct PurgeAccountUseCase {
    repositories: Repositories,
}

impl PurgeAccountUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeAccountRequest,
    ) -> Result<PurgeAccountResponse, UseCaseError> {
        actor.require_owner()?;

        let account = self
            .repositories
            .accounts
            .find_any(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        if !self
            .repositories
            .credit_cards
            .of_accounts(actor.company_id(), &[account.id()])
            .await?
            .is_empty()
        {
            return Err(account_of_card());
        }
        if self
            .repositories
            .accounts
            .has_transactions(actor.company_id(), account.id())
            .await?
        {
            return Err(rule(
                "account_has_transactions",
                "A conta tem lançamentos e não pode ser apagada.",
            ));
        }

        check_without_card(&self.repositories, actor.company_id(), account.id(), true).await?;

        let action = ActionPerformed::new(actor, "finance.account.purge", "account", account.id())
            .before(account_json(&account))
            .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        changes.purged_accounts.push(account.clone());
        if let Err(error) = self.repositories.unit_of_work.commit(changes).await {
            return Err(has_card(
                &self.repositories,
                actor.company_id(),
                account.id(),
                error.into(),
            )
            .await);
        }

        Ok(PurgeAccountResponse { data: account })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal};
    use crate::enterprise::value_objects::cash_direction::CashDirection;

    #[tokio::test]
    async fn the_owner_purges_an_account_without_transactions() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);

        PurgeAccountUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), PurgeAccountRequest { id: account.id() })
            .await
            .unwrap();

        assert!(kit.store.state().accounts.is_empty());
        assert_eq!(kit.store.action_names(), ["finance.account.purge"]);
    }

    #[tokio::test]
    async fn an_account_with_transactions_is_kept() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        kit.manual_transaction(&account, CashDirection::In, 100, "2026-02-01");

        assert!(matches!(
            PurgeAccountUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), PurgeAccountRequest { id: account.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "account_has_transactions",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_the_owner_purges() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);

        assert!(matches!(
            PurgeAccountUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["account:delete"]),
                    PurgeAccountRequest { id: account.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_name_and_the_bank_details_of_what_was_purged() {
        let kit = Kit::new();
        let account = kit.bank_account("Banco do Brasil", 0);

        PurgeAccountUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), PurgeAccountRequest { id: account.id() })
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert!(action.before.is_some() && action.after.is_none());
        assert_typed_text_is_personal(action, &["Banco do Brasil", "001", "1234", "98765-0"]);
        assert!(action.subject_ids.is_empty());
    }
}
