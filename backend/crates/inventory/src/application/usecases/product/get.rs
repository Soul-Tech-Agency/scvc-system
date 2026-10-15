use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::enterprise::entities::product::Product;

pub struct GetProductRequest {
    pub id: Uuid,
}

pub struct GetProductResponse {
    pub data: Product,
}

pub struct GetProductUseCase {
    product_repository: Arc<dyn ProductRepository>,
}

impl GetProductUseCase {
    pub fn new(product_repository: Arc<dyn ProductRepository>) -> Self {
        Self { product_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetProductRequest,
    ) -> Result<GetProductResponse, UseCaseError> {
        actor.require("product:read")?;

        let product = self
            .product_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("product"))?;

        Ok(GetProductResponse { data: product })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{diesel, member};

    #[tokio::test]
    async fn gets_a_product_of_the_company() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let repository = Arc::new(FakeProductRepository::with(vec![product.clone()]));

        let found = GetProductUseCase::new(repository)
            .handle(
                &member(company_id, &["product:read"]),
                GetProductRequest { id: product.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(found, product);
    }

    #[tokio::test]
    async fn a_product_of_another_company_or_removed_is_not_found() {
        let company_id = Uuid::now_v7();
        let elsewhere = diesel(Uuid::now_v7());
        let mut removed = diesel(company_id);
        removed.remove();
        let usecase = GetProductUseCase::new(Arc::new(FakeProductRepository::with(vec![
            elsewhere.clone(),
            removed.clone(),
        ])));

        for id in [elsewhere.id(), removed.id()] {
            assert!(matches!(
                usecase
                    .handle(
                        &member(company_id, &["product:read"]),
                        GetProductRequest { id }
                    )
                    .await,
                Err(UseCaseError::NotFound("product"))
            ));
        }
    }

    #[tokio::test]
    async fn requires_product_read() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);

        assert!(matches!(
            GetProductUseCase::new(Arc::new(FakeProductRepository::with(vec![product.clone()])))
                .handle(
                    &member(company_id, &[]),
                    GetProductRequest { id: product.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("product:read"))
        ));
    }
}
