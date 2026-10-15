use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::withdrawal::Withdrawal;

pub struct GetWithdrawalRequest {
    pub id: Uuid,
}

pub struct GetWithdrawalResponse {
    pub data: Withdrawal,
    pub labels: Labels,
}

pub struct GetWithdrawalUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetWithdrawalUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetWithdrawalRequest,
    ) -> Result<GetWithdrawalResponse, UseCaseError> {
        actor.require("withdrawal:read")?;

        let withdrawal = self
            .repositories
            .withdrawals
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("withdrawal"))?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&withdrawal)),
        )
        .await?;

        Ok(GetWithdrawalResponse {
            data: withdrawal,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn gets_a_withdrawal_of_the_company() {
        let kit = Kit::new();
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        let usecase = GetWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let response = usecase
            .handle(
                &kit.member(&["withdrawal:read"]),
                GetWithdrawalRequest {
                    id: withdrawal.id(),
                },
            )
            .await
            .unwrap();
        assert_eq!(response.data, withdrawal);
        assert_eq!(response.labels.partner(kit.producer), Some("João da Silva"));

        let other = Kit::new();
        assert!(matches!(
            GetWithdrawalUseCase::new(other.repositories.clone(), other.ports.clone())
                .handle(
                    &other.owner(),
                    GetWithdrawalRequest {
                        id: withdrawal.id()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("withdrawal"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&[]),
                    GetWithdrawalRequest {
                        id: withdrawal.id()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("withdrawal:read"))
        ));
    }
}
