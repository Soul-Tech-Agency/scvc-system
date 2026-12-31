use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{hide_advances, hide_payroll, label_ids};
use crate::application::repositories::traits::transaction_repository::TransactionEntry;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, refuse_hidden_pay};

pub struct GetTransactionRequest {
    pub id: Uuid,
}

pub struct GetTransactionResponse {
    pub data: TransactionEntry,
    pub labels: Labels,
}

pub struct GetTransactionUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetTransactionUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTransactionRequest,
    ) -> Result<GetTransactionResponse, UseCaseError> {
        actor.require("transaction:read")?;
        refuse_hidden_pay(&self.repositories, actor, request.id, "transaction").await?;

        let mut entry = self
            .repositories
            .transactions
            .entry(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("transaction"))?;
        hide_payroll(&self.repositories, actor, std::slice::from_mut(&mut entry)).await?;
        hide_advances(actor, std::slice::from_mut(&mut entry));
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&entry)),
        )
        .await?;

        Ok(GetTransactionResponse {
            data: entry,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::enterprise::value_objects::cash_direction::CashDirection;

    #[tokio::test]
    async fn gets_a_transaction_with_its_names() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let transaction = kit.manual_transaction(&account, CashDirection::Out, 500, "2026-03-10");

        let response = GetTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["transaction:read"]),
                GetTransactionRequest {
                    id: transaction.id(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.balance_after, -500);
        assert_eq!(
            response
                .labels
                .category(response.data.category_id.unwrap())
                .map(|category| category.name()),
            Some("Energia")
        );
    }

    #[tokio::test]
    async fn another_company_is_not_found_and_reading_needs_permission() {
        let kit = Kit::new();
        let other = Kit::new();
        let account = other.account("Caixa", 0);
        let transaction = other.manual_transaction(&account, CashDirection::Out, 500, "2026-03-10");
        let usecase = GetTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    GetTransactionRequest {
                        id: transaction.id()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("transaction"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&[]),
                    GetTransactionRequest {
                        id: transaction.id()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("transaction:read"))
        ));
    }
}
