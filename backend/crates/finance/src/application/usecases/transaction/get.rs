use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::TransactionRepository;
use crate::enterprise::entities::Transaction;

pub(crate) struct GetTransactionRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetTransactionResponse {
    pub(crate) data: Transaction,
}

pub(crate) struct GetTransactionUseCase {
    transaction_repository: Arc<dyn TransactionRepository>,
}

impl GetTransactionUseCase {
    pub(crate) fn new(transaction_repository: Arc<dyn TransactionRepository>) -> Self {
        Self {
            transaction_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetTransactionRequest,
    ) -> Result<GetTransactionResponse, UseCaseError> {
        actor.require("transaction:read")?;

        let data = self
            .transaction_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("transaction"))?;

        Ok(GetTransactionResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_forbidden, is_not_found, owner, restricted};

    #[tokio::test]
    async fn an_unknown_transaction_is_not_found() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let usecase = GetTransactionUseCase::new(fake);
        let missing = usecase
            .handle(
                &owner(company_id),
                GetTransactionRequest { id: Uuid::now_v7() },
            )
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company_id, &[]),
                GetTransactionRequest { id: Uuid::now_v7() },
            )
            .await;
        assert!(is_not_found(&missing));
        assert!(is_forbidden(&forbidden));
    }
}
