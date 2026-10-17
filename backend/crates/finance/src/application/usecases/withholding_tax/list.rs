use shared_kernel::{Actor, PageMeta, UseCaseError};

use super::label_ids;
use crate::application::repositories::traits::withholding_tax_repository::WithholdingTaxFilter;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page};
use crate::enterprise::entities::withholding_tax::WithholdingTax;

pub struct ListWithholdingTaxesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub active: Option<bool>,
}

pub struct ListWithholdingTaxesResponse {
    pub data: Vec<WithholdingTax>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListWithholdingTaxesUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListWithholdingTaxesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListWithholdingTaxesRequest,
    ) -> Result<ListWithholdingTaxesResponse, UseCaseError> {
        actor.require("withholding_tax:read")?;
        let page = page(request.page, request.per_page)?;

        let taxes = self
            .repositories
            .withholding_taxes
            .list(
                actor.company_id(),
                &WithholdingTaxFilter {
                    active: request.active,
                },
                &page,
            )
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(taxes.items.iter()),
        )
        .await?;

        Ok(ListWithholdingTaxesResponse {
            meta: PageMeta::new(&page, taxes.total),
            data: taxes.items,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    fn request(active: Option<bool>) -> ListWithholdingTaxesRequest {
        ListWithholdingTaxesRequest {
            page: None,
            per_page: None,
            active,
        }
    }

    #[tokio::test]
    async fn lists_the_company_taxes_by_name_without_the_removed_ones() {
        let kit = Kit::new();
        let other = Kit::new();
        let senar = kit.withholding_tax("Senar", 20, true);
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let mut removed = kit.withholding_tax("Antigo", 100, true);
        removed.remove();
        kit.store_tax(&removed);
        other.withholding_tax("Outro", 100, true);

        let response =
            ListWithholdingTaxesUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&["withholding_tax:read"]), request(None))
                .await
                .unwrap();

        assert_eq!(response.data, [funrural, senar]);
        assert_eq!(response.meta.total, 2);
        assert_eq!(
            response.labels.partner(kit.government),
            Some("Receita Federal")
        );
    }

    #[tokio::test]
    async fn filters_by_active() {
        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let mut inactive = kit.withholding_tax("Senar", 20, true);
        inactive.set_active(false);
        kit.store_tax(&inactive);
        let usecase = ListWithholdingTaxesUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let active = usecase
            .handle(&kit.owner(), request(Some(true)))
            .await
            .unwrap();
        let inactive_only = usecase
            .handle(&kit.owner(), request(Some(false)))
            .await
            .unwrap();

        assert_eq!(active.data, [funrural]);
        assert_eq!(inactive_only.data, [inactive]);
    }

    #[tokio::test]
    async fn pages_by_name_and_refuses_a_page_outside_the_bounds() {
        let kit = Kit::new();
        let funrural = kit.withholding_tax("Funrural", 163, true);
        let senar = kit.withholding_tax("Senar", 20, true);
        let usecase = ListWithholdingTaxesUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let paged = |page, per_page| ListWithholdingTaxesRequest {
            page,
            per_page,
            active: None,
        };

        let first = usecase
            .handle(&kit.owner(), paged(Some(1), Some(1)))
            .await
            .unwrap();
        let second = usecase
            .handle(&kit.owner(), paged(Some(2), Some(1)))
            .await
            .unwrap();

        assert_eq!(first.data, [funrural]);
        assert_eq!(second.data, [senar]);
        assert_eq!(
            (second.meta.page, second.meta.per_page, second.meta.total),
            (2, 1, 2)
        );
        for (page, per_page, field) in [
            (Some(0), None, "page"),
            (None, Some(0), "per_page"),
            (None, Some(101), "per_page"),
        ] {
            assert!(matches!(
                usecase.handle(&kit.owner(), paged(page, per_page)).await,
                Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid { field: got, .. })) if got == field
            ));
        }
    }

    #[tokio::test]
    async fn requires_withholding_tax_read() {
        let kit = Kit::new();

        assert!(matches!(
            ListWithholdingTaxesUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&["purchase:read"]), request(None))
                .await,
            Err(UseCaseError::Forbidden("withholding_tax:read"))
        ));
    }
}
