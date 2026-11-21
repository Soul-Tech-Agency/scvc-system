use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{AccountRepository, AccountView};

pub(crate) struct GetAccountRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetAccountResponse {
    pub(crate) data: AccountView,
}

pub(crate) struct GetAccountUseCase {
    account_repository: Arc<dyn AccountRepository>,
}

impl GetAccountUseCase {
    pub(crate) fn new(account_repository: Arc<dyn AccountRepository>) -> Self {
        Self { account_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetAccountRequest,
    ) -> Result<GetAccountResponse, UseCaseError> {
        actor.require("account:read")?;

        let data = self
            .account_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;

        Ok(GetAccountResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_forbidden, is_not_found, owner, restricted};
    use crate::enterprise::entities::account::tests::cash;

    #[tokio::test]
    async fn gets_an_account_of_the_company_only() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let account = cash(company_id, "Caixa");
        fake.add_account(account.clone());
        let usecase = GetAccountUseCase::new(fake.clone());

        let found = usecase
            .handle(&owner(company_id), GetAccountRequest { id: account.id() })
            .await;
        let other = usecase
            .handle(
                &owner(Uuid::now_v7()),
                GetAccountRequest { id: account.id() },
            )
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company_id, &[]),
                GetAccountRequest { id: account.id() },
            )
            .await;

        assert_eq!(found.unwrap().data.account.id(), account.id());
        assert!(is_not_found(&other));
        assert!(is_forbidden(&forbidden));
    }
}
