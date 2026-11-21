use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::{AccountRepository, AccountView};

pub(crate) struct ListAccountsRequest {
    pub(crate) page: PageRequest,
}

pub(crate) struct ListAccountsResponse {
    pub(crate) data: Vec<AccountView>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListAccountsUseCase {
    account_repository: Arc<dyn AccountRepository>,
}

impl ListAccountsUseCase {
    pub(crate) fn new(account_repository: Arc<dyn AccountRepository>) -> Self {
        Self { account_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListAccountsRequest,
    ) -> Result<ListAccountsResponse, UseCaseError> {
        actor.require("account:read")?;

        let page = self
            .account_repository
            .list(actor.company_id(), &request.page)
            .await?;

        Ok(ListAccountsResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::owner;
    use crate::enterprise::entities::account::tests::cash;

    #[tokio::test]
    async fn lists_by_name() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        fake.add_account(cash(company_id, "Caixa B"));
        fake.add_account(cash(company_id, "Caixa A"));
        fake.add_account(cash(Uuid::now_v7(), "Outra"));

        let response = ListAccountsUseCase::new(fake)
            .handle(
                &owner(company_id),
                ListAccountsRequest {
                    page: PageRequest::new(None, None).unwrap(),
                },
            )
            .await
            .unwrap();

        let names: Vec<_> = response
            .data
            .iter()
            .map(|v| v.account.name().to_string())
            .collect();
        assert_eq!(names, vec!["Caixa A", "Caixa B"]);
        assert_eq!(response.meta.total, 2);
    }
}
