use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::withholding_tax::WithholdingTax;

pub struct GetWithholdingTaxRequest {
    pub id: Uuid,
}

pub struct GetWithholdingTaxResponse {
    pub data: WithholdingTax,
    pub labels: Labels,
}

pub struct GetWithholdingTaxUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetWithholdingTaxUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetWithholdingTaxRequest,
    ) -> Result<GetWithholdingTaxResponse, UseCaseError> {
        actor.require("withholding_tax:read")?;

        let tax = self
            .repositories
            .withholding_taxes
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("withholding_tax"))?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&tax)),
        )
        .await?;

        Ok(GetWithholdingTaxResponse { data: tax, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn gets_a_tax_with_its_payee_name() {
        let kit = Kit::new();
        let tax = kit.withholding_tax("Funrural", 163, true);

        let response = GetWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["withholding_tax:read"]),
                GetWithholdingTaxRequest { id: tax.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data, tax);
        assert_eq!(
            response.labels.partner(kit.government),
            Some("Receita Federal")
        );
    }

    #[tokio::test]
    async fn a_removed_tax_or_one_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        let mut removed = kit.withholding_tax("Senar", 20, true);
        removed.remove();
        kit.store_tax(&removed);
        let foreign = other.withholding_tax("Funrural", 163, true);
        let usecase = GetWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for id in [removed.id(), foreign.id()] {
            assert!(matches!(
                usecase
                    .handle(&kit.owner(), GetWithholdingTaxRequest { id })
                    .await,
                Err(UseCaseError::NotFound("withholding_tax"))
            ));
        }
    }

    #[tokio::test]
    async fn requires_withholding_tax_read() {
        let kit = Kit::new();

        assert!(matches!(
            GetWithholdingTaxUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["purchase:read"]),
                    GetWithholdingTaxRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("withholding_tax:read"))
        ));
    }
}
