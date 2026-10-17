use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::{LabelIds, Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::quality_standard::QualityStandard;

pub struct GetQualityStandardRequest {
    pub product_id: Uuid,
}

pub struct GetQualityStandardResponse {
    pub data: QualityStandard,
    pub labels: Labels,
}

pub struct GetQualityStandardUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetQualityStandardUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetQualityStandardRequest,
    ) -> Result<GetQualityStandardResponse, UseCaseError> {
        actor.require("quality_standard:read")?;

        let standard = self
            .repositories
            .quality_standards
            .find(actor.company_id(), request.product_id)
            .await?
            .ok_or(UseCaseError::NotFound("quality_standard"))?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            LabelIds {
                products: vec![standard.product_id()],
                ..LabelIds::default()
            },
        )
        .await?;
        Ok(GetQualityStandardResponse {
            data: standard,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::quality_standard::testing::{
        seed_foreign_standard, seed_standard, soybean_standard,
    };

    fn usecase(kit: &Kit) -> GetQualityStandardUseCase {
        GetQualityStandardUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    #[tokio::test]
    async fn reads_the_product_standard_with_the_product_name() {
        let kit = Kit::new();
        let standard = seed_standard(&kit, kit.soybean.id, &soybean_standard());

        let response = usecase(&kit)
            .handle(
                &kit.member(&["quality_standard:read"]),
                GetQualityStandardRequest {
                    product_id: kit.soybean.id,
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, standard);
        assert_eq!(
            response
                .labels
                .product(kit.soybean.id)
                .map(|product| product.name.as_str()),
            Some("Soja")
        );
    }

    #[tokio::test]
    async fn a_product_without_a_standard_or_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        seed_standard(&other, other.soybean.id, &soybean_standard());

        for product_id in [kit.corn.id, other.soybean.id] {
            assert!(matches!(
                usecase(&kit)
                    .handle(&kit.owner(), GetQualityStandardRequest { product_id })
                    .await,
                Err(UseCaseError::NotFound("quality_standard"))
            ));
        }
    }

    #[tokio::test]
    async fn the_standard_of_another_company_for_the_same_product_is_not_found() {
        let kit = Kit::new();
        seed_foreign_standard(&kit, kit.soybean.id, &soybean_standard());

        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    GetQualityStandardRequest {
                        product_id: kit.soybean.id,
                    },
                )
                .await,
            Err(UseCaseError::NotFound("quality_standard"))
        ));
    }

    #[tokio::test]
    async fn requires_quality_standard_read() {
        let kit = Kit::new();
        seed_standard(&kit, kit.soybean.id, &soybean_standard());

        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.member(&["contract:read", "quality_standard:update"]),
                    GetQualityStandardRequest {
                        product_id: kit.soybean.id,
                    },
                )
                .await,
            Err(UseCaseError::Forbidden("quality_standard:read"))
        ));
    }
}
