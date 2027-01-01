use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, refuse_hidden_pay};
use crate::enterprise::entities::settlement::Settlement;

pub struct GetSettlementRequest {
    pub id: Uuid,
}

pub struct GetSettlementResponse {
    pub data: Settlement,
    pub labels: Labels,
}

pub struct GetSettlementUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetSettlementUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetSettlementRequest,
    ) -> Result<GetSettlementResponse, UseCaseError> {
        actor.require("settlement:read")?;
        refuse_hidden_pay(&self.repositories, actor, request.id, "settlement").await?;

        let settlement = self
            .repositories
            .settlements
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("settlement"))?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&settlement)),
        )
        .await?;

        Ok(GetSettlementResponse {
            data: settlement,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::entities::settlement::SettlementDraft;

    #[tokio::test]
    async fn gets_a_settlement_of_the_company_with_its_account_name() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let settlement = Settlement::new(SettlementDraft {
            company_id: kit.company_id,
            title_id: Uuid::now_v7(),
            installment_number: 1,
            account_id: account.id(),
            amount: 100,
            interest: 0,
            discount: 0,
            settled_on: date("2026-04-10"),
        })
        .unwrap();
        kit.store
            .seed(|state| state.settlements.push(settlement.clone()));
        let usecase = GetSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let response = usecase
            .handle(
                &kit.member(&["settlement:read"]),
                GetSettlementRequest {
                    id: settlement.id(),
                },
            )
            .await
            .unwrap();
        assert_eq!(response.labels.account(account.id()), Some("Caixa"));
        let other = Kit::new();
        assert!(matches!(
            GetSettlementUseCase::new(other.repositories.clone(), other.ports.clone())
                .handle(
                    &other.owner(),
                    GetSettlementRequest {
                        id: settlement.id()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("settlement"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&[]),
                    GetSettlementRequest {
                        id: settlement.id()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("settlement:read"))
        ));
    }
}
