use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::{LabelIds, Labels, Ports, Repositories, load_labels, page};
use crate::enterprise::entities::quality_standard::QualityStandard;

pub struct ListQualityStandardsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub product_id: Option<Uuid>,
}

pub struct ListQualityStandardsResponse {
    pub data: Vec<QualityStandard>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListQualityStandardsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListQualityStandardsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListQualityStandardsRequest,
    ) -> Result<ListQualityStandardsResponse, UseCaseError> {
        actor.require("quality_standard:read")?;
        let page = page(request.page, request.per_page)?;

        let mut standards = self
            .repositories
            .quality_standards
            .list(actor.company_id(), request.product_id)
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            LabelIds {
                products: standards.iter().map(QualityStandard::product_id).collect(),
                ..LabelIds::default()
            },
        )
        .await?;
        standards.sort_by_cached_key(|standard| {
            let name = labels
                .product(standard.product_id())
                .map(|product| product.name.to_lowercase());
            (name.is_none(), name, standard.product_id())
        });
        let total = standards.len() as i64;
        let offset = usize::try_from(page.offset()).unwrap_or(usize::MAX);
        let limit = usize::try_from(page.limit()).unwrap_or(usize::MAX);

        Ok(ListQualityStandardsResponse {
            data: standards.into_iter().skip(offset).take(limit).collect(),
            meta: PageMeta::new(&page, total),
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::quality_standard::testing::{
        maximum, seed_foreign_standard, seed_standard, soybean_standard,
    };

    fn request(product_id: Option<Uuid>) -> ListQualityStandardsRequest {
        ListQualityStandardsRequest {
            page: None,
            per_page: None,
            product_id,
        }
    }

    fn usecase(kit: &Kit) -> ListQualityStandardsUseCase {
        ListQualityStandardsUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    #[tokio::test]
    async fn lists_the_company_standards_by_product_name() {
        let kit = Kit::new();
        let other = Kit::new();
        let soybean = seed_standard(&kit, kit.soybean.id, &soybean_standard());
        let corn = seed_standard(&kit, kit.corn.id, &[maximum("Umidade", "14.5", "percent")]);
        seed_standard(&other, other.soybean.id, &soybean_standard());

        let response = usecase(&kit)
            .handle(&kit.member(&["quality_standard:read"]), request(None))
            .await
            .unwrap();

        assert_eq!(response.data, [corn, soybean]);
        assert_eq!(response.meta.total, 2);
        assert_eq!(
            response
                .labels
                .product(kit.corn.id)
                .map(|product| product.name.as_str()),
            Some("Milho")
        );
    }

    #[tokio::test]
    async fn never_lists_the_standards_of_another_company_in_the_same_store() {
        let kit = Kit::new();
        let soybean = seed_standard(&kit, kit.soybean.id, &soybean_standard());
        seed_foreign_standard(&kit, kit.soybean.id, &[maximum("Umidade", "12", "percent")]);
        seed_foreign_standard(&kit, kit.corn.id, &[maximum("Umidade", "12", "percent")]);

        let all = usecase(&kit)
            .handle(&kit.owner(), request(None))
            .await
            .unwrap();
        let corn = usecase(&kit)
            .handle(&kit.owner(), request(Some(kit.corn.id)))
            .await
            .unwrap();

        assert_eq!(all.data, [soybean]);
        assert_eq!(all.meta.total, 1);
        assert!(corn.data.is_empty());
        assert_eq!(corn.meta.total, 0);
    }

    #[tokio::test]
    async fn filters_by_product() {
        let kit = Kit::new();
        let soybean = seed_standard(&kit, kit.soybean.id, &soybean_standard());
        seed_standard(&kit, kit.corn.id, &[maximum("Umidade", "14.5", "percent")]);

        let response = usecase(&kit)
            .handle(&kit.owner(), request(Some(kit.soybean.id)))
            .await
            .unwrap();

        assert_eq!(response.data, [soybean]);
        assert_eq!(response.meta.total, 1);
    }

    #[tokio::test]
    async fn pages_by_product_name_and_refuses_a_page_outside_the_bounds() {
        let kit = Kit::new();
        let soybean = seed_standard(&kit, kit.soybean.id, &soybean_standard());
        let corn = seed_standard(&kit, kit.corn.id, &[maximum("Umidade", "14.5", "percent")]);
        let paged = |page, per_page| ListQualityStandardsRequest {
            page,
            per_page,
            product_id: None,
        };

        let first = usecase(&kit)
            .handle(&kit.owner(), paged(Some(1), Some(1)))
            .await
            .unwrap();
        let second = usecase(&kit)
            .handle(&kit.owner(), paged(Some(2), Some(1)))
            .await
            .unwrap();

        assert_eq!(first.data, [corn]);
        assert_eq!(second.data, [soybean]);
        assert_eq!(
            (second.meta.page, second.meta.per_page, second.meta.total),
            (2, 1, 2)
        );
        assert!(matches!(
            usecase(&kit)
                .handle(&kit.owner(), paged(Some(0), None))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "page",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_quality_standard_read() {
        let kit = Kit::new();

        assert!(matches!(
            usecase(&kit)
                .handle(&kit.member(&["contract:read"]), request(None))
                .await,
            Err(UseCaseError::Forbidden("quality_standard:read"))
        ));
    }
}
