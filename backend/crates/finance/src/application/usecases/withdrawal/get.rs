use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::WithdrawalRepository;
use crate::enterprise::entities::Withdrawal;

pub(crate) struct GetWithdrawalRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetWithdrawalResponse {
    pub(crate) data: Withdrawal,
}

pub(crate) struct GetWithdrawalUseCase {
    withdrawal_repository: Arc<dyn WithdrawalRepository>,
}

impl GetWithdrawalUseCase {
    pub(crate) fn new(withdrawal_repository: Arc<dyn WithdrawalRepository>) -> Self {
        Self {
            withdrawal_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetWithdrawalRequest,
    ) -> Result<GetWithdrawalResponse, UseCaseError> {
        actor.require("withdrawal:read")?;

        let data = self
            .withdrawal_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("withdrawal"))?;

        Ok(GetWithdrawalResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_not_found, owner};
    use crate::enterprise::entities::withdrawal::tests::withdrawal;

    #[tokio::test]
    async fn gets_a_withdrawal_of_the_company_only() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let taken = withdrawal(company_id, 1_000);
        fake.add_withdrawal(taken.clone());
        let usecase = GetWithdrawalUseCase::new(fake);

        assert!(
            usecase
                .handle(&owner(company_id), GetWithdrawalRequest { id: taken.id() })
                .await
                .is_ok()
        );
        assert!(is_not_found(
            &usecase
                .handle(
                    &owner(Uuid::now_v7()),
                    GetWithdrawalRequest { id: taken.id() }
                )
                .await
        ));
    }
}
