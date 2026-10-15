use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::products;
use crate::application::ports::product_catalog::{ProductCatalog, ProductInfo};
use crate::application::repositories::traits::product_tax_repository::ProductTaxRepository;
use crate::enterprise::entities::product_tax::ProductTax;

pub struct GetProductTaxRequest {
    pub product_id: Uuid,
}

pub struct GetProductTaxResponse {
    pub data: ProductTax,
    pub product: Option<ProductInfo>,
}

pub struct GetProductTaxUseCase {
    product_tax_repository: Arc<dyn ProductTaxRepository>,
    catalog: Arc<dyn ProductCatalog>,
}

impl GetProductTaxUseCase {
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
        request: GetProductTaxRequest,
    ) -> Result<GetProductTaxResponse, UseCaseError> {
        actor.require("product_tax:read")?;

        let tax = self
            .product_tax_repository
            .find(actor.company_id(), request.product_id)
            .await?
            .ok_or(UseCaseError::NotFound("product_tax"))?;
        let mut products = products(
            self.catalog.as_ref(),
            actor.company_id(),
            vec![tax.product_id()],
        )
        .await?;

        Ok(GetProductTaxResponse {
            product: products.remove(&tax.product_id()),
            data: tax,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::repositories::fakes::product_tax_repository::FakeProductTaxRepository;
    use crate::application::usecases::fixtures::{member, product_tax};

    #[tokio::test]
    async fn gives_the_fiscal_data_with_the_products_name() {
        let (company_id, product_id) = (Uuid::now_v7(), Uuid::now_v7());
        let usecase = GetProductTaxUseCase::new(
            Arc::new(FakeProductTaxRepository::with(vec![product_tax(
                company_id, product_id,
            )])),
            Arc::new(FakeProductCatalog::default().with(company_id, product_id, "Milho")),
        );

        let response = usecase
            .handle(
                &member(company_id, &["product_tax:read"]),
                GetProductTaxRequest { product_id },
            )
            .await
            .unwrap();

        assert_eq!(response.data.ncm().as_str(), "10059010");
        assert_eq!(response.product.unwrap().name, "Milho");
    }

    #[tokio::test]
    async fn another_companys_or_a_missing_one_is_not_found() {
        let product_id = Uuid::now_v7();
        let usecase = GetProductTaxUseCase::new(
            Arc::new(FakeProductTaxRepository::with(vec![product_tax(
                Uuid::now_v7(),
                product_id,
            )])),
            Arc::new(FakeProductCatalog::default()),
        );

        assert!(matches!(
            usecase
                .handle(
                    &member(Uuid::now_v7(), &["product_tax:read"]),
                    GetProductTaxRequest { product_id },
                )
                .await,
            Err(UseCaseError::NotFound("product_tax"))
        ));
    }

    #[tokio::test]
    async fn requires_product_tax_read() {
        let usecase = GetProductTaxUseCase::new(
            Arc::new(FakeProductTaxRepository::default()),
            Arc::new(FakeProductCatalog::default()),
        );

        assert!(matches!(
            usecase
                .handle(
                    &member(Uuid::now_v7(), &["invoice:read"]),
                    GetProductTaxRequest {
                        product_id: Uuid::now_v7()
                    },
                )
                .await,
            Err(UseCaseError::Forbidden("product_tax:read"))
        ));
    }
}
