use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::ProductRepository;
use crate::enterprise::entities::Product;

pub(crate) struct GetProductRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetProductResponse {
    pub(crate) data: Product,
}

pub(crate) struct GetProductUseCase {
    product_repository: Arc<dyn ProductRepository>,
}

impl GetProductUseCase {
    pub(crate) fn new(product_repository: Arc<dyn ProductRepository>) -> Self {
        Self { product_repository }
    }

    pub(crate) async fn handle(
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
    use chrono::Utc;

    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{is_forbidden, is_not_found, owner, restricted};
    use crate::enterprise::entities::product::tests::diesel;

    #[tokio::test]
    async fn gets_a_product_of_the_company() {
        let fake = FakeInventory::new();
        let product = diesel(Uuid::now_v7());
        fake.add_product(product.clone());

        let found = GetProductUseCase::new(fake.clone())
            .handle(
                &restricted(product.company_id(), &["product:read"]),
                GetProductRequest { id: product.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(found, product);
    }

    #[tokio::test]
    async fn another_company_or_a_removed_product_is_not_found() {
        let fake = FakeInventory::new();
        let product = diesel(Uuid::now_v7());
        let mut removed = diesel(product.company_id());
        removed.remove(Utc::now());
        fake.add_product(product.clone());
        fake.add_product(removed.clone());
        let usecase = GetProductUseCase::new(fake.clone());

        assert!(is_not_found(
            &usecase
                .handle(
                    &owner(Uuid::now_v7()),
                    GetProductRequest { id: product.id() }
                )
                .await
        ));
        assert!(is_not_found(
            &usecase
                .handle(
                    &owner(product.company_id()),
                    GetProductRequest { id: removed.id() }
                )
                .await
        ));
        assert!(is_forbidden(
            &usecase
                .handle(
                    &restricted(product.company_id(), &[]),
                    GetProductRequest { id: product.id() }
                )
                .await
        ));
    }
}
