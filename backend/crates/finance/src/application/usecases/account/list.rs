use shared_kernel::{Actor, PageMeta, UseCaseError};

use crate::application::repositories::traits::account_repository::{AccountTotals, AccountView};
use crate::application::usecases::{Repositories, page, parse};

pub struct ListAccountsRequest {
    pub kind: Option<String>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListAccountsResponse {
    pub data: Vec<AccountView>,
    pub meta: PageMeta,
    pub totals: AccountTotals,
}

pub struct ListAccountsUseCase {
    repositories: Repositories,
}

impl ListAccountsUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListAccountsRequest,
    ) -> Result<ListAccountsResponse, UseCaseError> {
        actor.require("account:read")?;
        let kind = parse(request.kind.as_deref())?;
        let page = page(request.page, request.per_page)?;

        let accounts = self
            .repositories
            .accounts
            .list(actor.company_id(), kind, &page)
            .await?;
        let totals = self
            .repositories
            .accounts
            .totals(actor.company_id())
            .await?;

        Ok(ListAccountsResponse {
            totals,
            meta: PageMeta::new(&page, accounts.total),
            data: accounts.items,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn lists_the_company_accounts_by_name() {
        let kit = Kit::new();
        kit.account("Sicredi", 0);
        kit.account("Caixa", 0);
        Kit::new().account("Outra", 0);

        let response = ListAccountsUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["account:read"]),
                ListAccountsRequest {
                    kind: None,
                    page: None,
                    per_page: None,
                },
            )
            .await
            .unwrap();

        let names: Vec<&str> = response
            .data
            .iter()
            .map(|view| view.account.name())
            .collect();
        assert_eq!(names, ["Caixa", "Sicredi"]);
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn requires_account_read_and_a_valid_page() {
        let kit = Kit::new();
        let usecase = ListAccountsUseCase::new(kit.repositories.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&[]),
                    ListAccountsRequest {
                        kind: None,
                        page: None,
                        per_page: None
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("account:read"))
        ));
        assert!(
            usecase
                .handle(
                    &kit.owner(),
                    ListAccountsRequest {
                        kind: None,
                        page: Some(0),
                        per_page: None
                    }
                )
                .await
                .is_err()
        );
    }
}
