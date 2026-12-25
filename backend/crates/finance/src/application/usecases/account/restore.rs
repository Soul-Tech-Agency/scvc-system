use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{NAME_IN_USE, PERSONAL_FIELDS, account_json};
use crate::application::repositories::traits::account_repository::AccountView;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Repositories, conflict};

pub struct RestoreAccountRequest {
    pub id: Uuid,
    pub version: i64,
}

pub struct RestoreAccountResponse {
    pub data: AccountView,
}

pub struct RestoreAccountUseCase {
    repositories: Repositories,
}

impl RestoreAccountUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RestoreAccountRequest,
    ) -> Result<RestoreAccountResponse, UseCaseError> {
        actor.require("account:delete")?;

        let view = self
            .repositories
            .accounts
            .view_removed(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        if view.account.version() != request.version {
            return Err(RepositoryError::Conflict("finance.accounts".to_string()).into());
        }
        if self
            .repositories
            .accounts
            .name_taken(actor.company_id(), view.account.name(), None)
            .await?
        {
            return Err(conflict("account_name_in_use", NAME_IN_USE));
        }
        let mut account = view.account.clone();
        account.bring_back();

        let action =
            ActionPerformed::new(actor, "finance.account.restore", "account", account.id())
                .before(account_json(&view.account))
                .after(account_json(&account))
                .personal_fields(PERSONAL_FIELDS);
        let mut changes = Changes::audited(action);
        changes.accounts.push(Stored::Changed(account.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        Ok(RestoreAccountResponse {
            data: AccountView { account, ..view },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::account::remove::{
        RemoveAccountRequest, RemoveAccountUseCase,
    };
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal};
    use crate::enterprise::entities::account::Account;
    use crate::enterprise::value_objects::cash_direction::CashDirection;

    async fn remove(kit: &Kit, account: &Account) {
        RemoveAccountUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), RemoveAccountRequest { id: account.id() })
            .await
            .unwrap();
    }

    fn stored_version(kit: &Kit, id: Uuid) -> i64 {
        kit.store
            .state()
            .accounts
            .iter()
            .find(|account| account.id() == id)
            .unwrap()
            .version()
    }

    async fn restore(
        kit: &Kit,
        actor: &Actor,
        id: Uuid,
        version: i64,
    ) -> Result<AccountView, UseCaseError> {
        RestoreAccountUseCase::new(kit.repositories.clone())
            .handle(actor, RestoreAccountRequest { id, version })
            .await
            .map(|response| response.data)
    }

    fn code(result: Result<AccountView, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Conflict { code, .. }) => code,
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_removed_account_comes_back_with_its_transactions() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        kit.manual_transaction(&account, CashDirection::In, 100, "2026-02-01");
        kit.manual_transaction(&account, CashDirection::Out, 100, "2026-02-02");
        remove(&kit, &account).await;

        let version = stored_version(&kit, account.id());
        let view = restore(
            &kit,
            &kit.member(&["account:delete"]),
            account.id(),
            version,
        )
        .await
        .unwrap();

        assert!(!view.account.is_removed());
        assert!(view.has_transactions);
        assert_eq!(view.balance, 0);
        assert!(!kit.store.state().accounts[0].is_removed());
    }

    #[tokio::test]
    async fn a_live_unknown_or_other_company_s_account_is_not_found() {
        let kit = Kit::new();
        let live = kit.account("Caixa", 0);
        let other = Kit::new();
        let foreign = other.account("Outra", 0);
        remove(&other, &foreign).await;

        for id in [live.id(), foreign.id(), Uuid::now_v7()] {
            assert!(matches!(
                restore(&kit, &kit.owner(), id, 0).await,
                Err(UseCaseError::NotFound("account"))
            ));
        }
    }

    #[tokio::test]
    async fn the_name_must_be_free_and_the_version_the_current_one() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        remove(&kit, &account).await;
        let version = stored_version(&kit, account.id());

        let stale = restore(&kit, &kit.owner(), account.id(), version + 1).await;
        kit.account("Caixa", 0);
        let taken = restore(&kit, &kit.owner(), account.id(), version).await;

        assert!(matches!(
            stale,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert_eq!(code(taken), "account_name_in_use");
        assert!(kit.store.state().accounts[0].is_removed());
    }

    #[tokio::test]
    async fn requires_account_delete() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        remove(&kit, &account).await;

        assert!(matches!(
            restore(&kit, &kit.member(&["account:update"]), account.id(), 1).await,
            Err(UseCaseError::Forbidden("account:delete"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_name_and_the_bank_details_before_and_after() {
        let kit = Kit::new();
        let account = kit.bank_account("Banco do Brasil", 0);
        remove(&kit, &account).await;

        let version = stored_version(&kit, account.id());
        restore(&kit, &kit.owner(), account.id(), version)
            .await
            .unwrap();

        let actions = kit.store.actions();
        let action = actions.last().unwrap();
        assert_eq!(action.action, "finance.account.restore");
        assert!(action.before.is_some() && action.after.is_some());
        assert_typed_text_is_personal(action, &["Banco do Brasil", "001", "1234", "98765-0"]);
    }
}
