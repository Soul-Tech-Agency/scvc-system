use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::products;
use crate::application::ports::product_catalog::{ProductCatalog, ProductInfo};
use crate::application::repositories::traits::product_tax_repository::ProductTaxRepository;
use crate::enterprise::entities::product_tax::ProductTax;

pub struct ListProductTaxesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListProductTaxesResponse {
    pub data: Vec<ProductTax>,
    pub meta: PageMeta,
    pub products: HashMap<Uuid, ProductInfo>,
}

pub struct ListProductTaxesUseCase {
    product_tax_repository: Arc<dyn ProductTaxRepository>,
    catalog: Arc<dyn ProductCatalog>,
}

impl ListProductTaxesUseCase {
    pub fn new(
        product_tax_repository: Arc<dyn ProductTaxRepository>,
        catalog: Arc<dyn ProductCatalog>,
    ) -> Self {
        Self {
            product_tax_repository,
            catalog,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListProductTaxesRequest,
    ) -> Result<ListProductTaxesResponse, UseCaseError> {
        actor.require("product_tax:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;

        let taxes = self
            .product_tax_repository
            .list(actor.company_id(), &page)
            .await?;
        let products = products(
            self.catalog.as_ref(),
            actor.company_id(),
            taxes.items.iter().map(ProductTax::product_id).collect(),
        )
        .await?;

        Ok(ListProductTaxesResponse {
            data: taxes.items,
            meta: PageMeta::new(&page, taxes.total),
            products,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::repositories::fakes::product_tax_repository::FakeProductTaxRepository;
    use crate::application::usecases::fixtures::{member, product_tax};

    #[tokio::test]
    async fn lists_the_companys_fiscal_data_with_the_product_names() {
        let company_id = Uuid::now_v7();
        let (corn, soy) = (Uuid::now_v7(), Uuid::now_v7());
        let usecase = ListProductTaxesUseCase::new(
            Arc::new(FakeProductTaxRepository::with(vec![
                product_tax(company_id, corn),
                product_tax(company_id, soy),
                product_tax(Uuid::now_v7(), Uuid::now_v7()),
            ])),
            Arc::new(
                FakeProductCatalog::default()
                    .with(company_id, corn, "Milho")
                    .with(company_id, soy, "Soja"),
            ),
        );

        let response = usecase
            .handle(
                &member(company_id, &["product_tax:read"]),
                ListProductTaxesRequest {
                    page: None,
                    per_page: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(response.meta.total, 2);
        assert_eq!(response.products.len(), 2);
        assert_eq!(response.products[&corn].name, "Milho");
    }

    #[tokio::test]
    async fn refuses_a_page_size_out_of_bounds_and_a_member_without_read() {
        let usecase = ListProductTaxesUseCase::new(
            Arc::new(FakeProductTaxRepository::default()),
            Arc::new(FakeProductCatalog::default()),
        );
        let company_id = Uuid::now_v7();

        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["product_tax:read"]),
                    ListProductTaxesRequest {
                        page: None,
                        per_page: Some(101),
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid { .. }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &[]),
                    ListProductTaxesRequest {
                        page: None,
                        per_page: None,
                    },
                )
                .await,
            Err(UseCaseError::Forbidden("product_tax:read"))
        ));
    }
}
