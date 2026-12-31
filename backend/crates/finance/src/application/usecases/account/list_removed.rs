use shared_kernel::{Actor, PageMeta, UseCaseError};

use crate::application::repositories::traits::account_repository::RemovedAccountView;
use crate::application::usecases::{Repositories, page};

pub struct ListRemovedAccountsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListRemovedAccountsResponse {
    pub data: Vec<RemovedAccountView>,
    pub meta: PageMeta,
}

pub struct ListRemovedAccountsUseCase {
    repositories: Repositories,
}

impl ListRemovedAccountsUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRemovedAccountsRequest,
    ) -> Result<ListRemovedAccountsResponse, UseCaseError> {
        actor.require("account:delete")?;
        let page = page(request.page, request.per_page)?;

        let accounts = self
            .repositories
            .accounts
            .list_removed(actor.company_id(), &page)
            .await?;

        Ok(ListRemovedAccountsResponse {
            meta: PageMeta::new(&page, accounts.total),
            data: accounts.items,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::account::remove::{
        RemoveAccountRequest, RemoveAccountUseCase,
    };
    use crate::application::usecases::fixtures::Kit;

    fn request() -> ListRemovedAccountsRequest {
        ListRemovedAccountsRequest {
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn lists_only_the_company_s_removed_accounts_the_latest_first() {
        let kit = Kit::new();
        kit.account("Sicredi", 0);
        let mut foreign = Kit::new().account("Outra", 0);
        foreign.remove();
        kit.store.seed(|state| state.accounts.push(foreign));
        for name in ["Banco antigo", "Caixa antigo"] {
            let account = kit.account(name, 0);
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
        }

        let response = ListRemovedAccountsUseCase::new(kit.repositories.clone())
            .handle(&kit.member(&["account:delete"]), request())
            .await
            .unwrap();

        let names: Vec<&str> = response
            .data
            .iter()
            .map(|row| row.view.account.name())
            .collect();
        assert_eq!(names, ["Caixa antigo", "Banco antigo"]);
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn requires_account_delete() {
        let kit = Kit::new();

        assert!(matches!(
            ListRemovedAccountsUseCase::new(kit.repositories.clone())
                .handle(&kit.member(&["account:read"]), request())
                .await,
            Err(UseCaseError::Forbidden("account:delete"))
        ));
    }
}
