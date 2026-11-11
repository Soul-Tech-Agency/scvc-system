use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::account_repository::AccountView;
use crate::application::usecases::Repositories;

pub struct GetAccountRequest {
    pub id: Uuid,
}

pub struct GetAccountResponse {
    pub data: AccountView,
    pub first_transaction_on: Option<NaiveDate>,
}

pub struct GetAccountUseCase {
    repositories: Repositories,
}

impl GetAccountUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetAccountRequest,
    ) -> Result<GetAccountResponse, UseCaseError> {
        actor.require("account:read")?;

        let view = self
            .repositories
            .accounts
            .view(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;

        let first_transaction_on = self
            .repositories
            .accounts
            .first_transaction_on(actor.company_id(), view.account.id())
            .await?;

        Ok(GetAccountResponse {
            data: view,
            first_transaction_on,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn gets_an_account_with_its_balance() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 1_000);

        let view = GetAccountUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["account:read"]),
                GetAccountRequest { id: account.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.account, account);
        assert_eq!(view.balance, 1_000);
        assert!(!view.has_transactions);
    }

    #[tokio::test]
    async fn another_company_or_a_removed_account_is_not_found() {
        let kit = Kit::new();
        let mut removed = kit.account("Velha", 0);
        removed.remove();
        kit.store.seed(|state| state.accounts[0] = removed.clone());
        let other = Kit::new().account("Outra", 0);

        for id in [removed.id(), other.id()] {
            assert!(matches!(
                GetAccountUseCase::new(kit.repositories.clone())
                    .handle(&kit.owner(), GetAccountRequest { id })
                    .await,
                Err(UseCaseError::NotFound("account"))
            ));
        }
    }

    #[tokio::test]
    async fn ac_16_a_card_of_another_company_is_not_found() {
        let kit = Kit::new();
        let own = kit.card_account("Cartão Visa", -5_000);
        let other = Kit::new().card_account("Cartão Elo", 0);
        let usecase = GetAccountUseCase::new(kit.repositories.clone());

        let view = usecase
            .handle(&kit.owner(), GetAccountRequest { id: own.id() })
            .await
            .unwrap()
            .data;
        assert_eq!(view.balance, -5_000);
        assert!(matches!(
            usecase
                .handle(&kit.owner(), GetAccountRequest { id: other.id() })
                .await,
            Err(UseCaseError::NotFound("account"))
        ));
    }

    #[tokio::test]
    async fn requires_account_read() {
        let kit = Kit::new();

        assert!(matches!(
            GetAccountUseCase::new(kit.repositories.clone())
                .handle(&kit.member(&[]), GetAccountRequest { id: Uuid::now_v7() })
                .await,
            Err(UseCaseError::Forbidden("account:read"))
        ));
    }
}
