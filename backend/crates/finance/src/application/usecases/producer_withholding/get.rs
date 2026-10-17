use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::withholding_tax_repository::ProducerTax;
use crate::application::usecases::{
    LabelIds, Labels, Ports, Repositories, load_labels, require_partner,
};

pub struct GetProducerWithholdingsRequest {
    pub producer_id: Uuid,
}

pub struct GetProducerWithholdingsResponse {
    pub data: Vec<ProducerTax>,
    pub producer_id: Uuid,
    pub labels: Labels,
}

pub struct GetProducerWithholdingsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetProducerWithholdingsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetProducerWithholdingsRequest,
    ) -> Result<GetProducerWithholdingsResponse, UseCaseError> {
        actor.require("withholding_tax:read")?;
        require_partner(&self.ports, actor.company_id(), request.producer_id).await?;

        let taxes = self
            .repositories
            .withholding_taxes
            .of_producer(actor.company_id(), request.producer_id)
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            LabelIds {
                partners: vec![request.producer_id],
                ..LabelIds::default()
            },
        )
        .await?;

        Ok(GetProducerWithholdingsResponse {
            data: taxes,
            producer_id: request.producer_id,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn each_tax_comes_with_the_producer_setting_and_whether_it_is_withheld_for_him() {
        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let senar = kit.withholding_tax("Senar", 20, true);
        let mut removed = kit.withholding_tax("Antigo", 100, true);
        removed.remove();
        kit.store_tax(&removed);
        kit.producer_setting(&funrural, false);

        let response =
            GetProducerWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["withholding_tax:read"]),
                    GetProducerWithholdingsRequest {
                        producer_id: kit.producer,
                    },
                )
                .await
                .unwrap();

        let view: Vec<(&str, Option<bool>, bool)> = response
            .data
            .iter()
            .map(|producer_tax| {
                (
                    producer_tax.tax.name(),
                    producer_tax.setting,
                    producer_tax.tax.withheld_for(producer_tax.setting),
                )
            })
            .collect();
        assert_eq!(
            view,
            [("Funrural", Some(false), false), ("Senar", None, true)]
        );
        assert_eq!(senar.id(), response.data[1].tax.id());
        assert_eq!(response.labels.partner(kit.producer), Some("João da Silva"));
    }

    #[tokio::test]
    async fn a_producer_of_another_company_is_not_found_and_reading_needs_permission() {
        let kit = Kit::new();
        let other = Kit::new();
        let usecase =
            GetProducerWithholdingsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    GetProducerWithholdingsRequest {
                        producer_id: other.producer,
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["purchase:read"]),
                    GetProducerWithholdingsRequest {
                        producer_id: kit.producer,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("withholding_tax:read"))
        ));
    }
}
