use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{NAME_IN_USE, product_json};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::product::Product;

pub struct UpdateProductRequest {
    pub id: Uuid,
    pub name: Option<String>,
    /// Missing keeps what is stored; `Some(None)` clears it.
    pub package_grams: Option<Option<i64>>,
}

pub struct UpdateProductResponse {
    pub data: Product,
}

pub struct UpdateProductUseCase {
    product_repository: Arc<dyn ProductRepository>,
}

impl UpdateProductUseCase {
    pub fn new(product_repository: Arc<dyn ProductRepository>) -> Self {
        Self { product_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateProductRequest,
    ) -> Result<UpdateProductResponse, UseCaseError> {
        actor.require("product:update")?;

        let mut product = self
            .product_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("product"))?;
        let before = product_json(&product);

        if let Some(name) = &request.name {
            product.rename(name)?;
        }
        if let Some(package_grams) = request.package_grams {
            product.set_package_grams(package_grams)?;
        }
        let after = product_json(&product);
        if before == after {
            return Ok(UpdateProductResponse { data: product });
        }

        if self
            .product_repository
            .name_taken(actor.company_id(), product.name(), Some(product.id()))
            .await?
        {
            return Err(conflict("product_name_in_use", NAME_IN_USE));
        }

        let action =
            ActionPerformed::new(actor, "inventory.product.update", "product", product.id())
                .before(before)
                .after(after);
        self.product_repository.save(&product, &action).await?;

        Ok(UpdateProductResponse { data: product })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{diesel, member, seed, urea};

    fn actor(company_id: Uuid) -> Actor {
        member(company_id, &["product:update"])
    }

    #[tokio::test]
    async fn renames_the_product_and_audits_before_and_after() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let repository = Arc::new(FakeProductRepository::with(vec![product.clone()]));

        let updated = UpdateProductUseCase::new(repository.clone())
            .handle(
                &actor(company_id),
                UpdateProductRequest {
                    id: product.id(),
                    name: Some("Diesel comum".to_string()),
                    package_grams: None,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "Diesel comum");
        assert_eq!(updated.category(), product.category());
        assert_eq!(repository.stored(product.id()), Some(updated));
        let action = &repository.actions()[0];
        assert_eq!(action.action, "inventory.product.update");
        assert_eq!(action.before.as_ref().unwrap()["name"], "Diesel S10");
        assert_eq!(action.after.as_ref().unwrap()["name"], "Diesel comum");
    }

    #[tokio::test]
    async fn the_same_name_writes_nothing() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let repository = Arc::new(FakeProductRepository::with(vec![product.clone()]));

        UpdateProductUseCase::new(repository.clone())
            .handle(
                &actor(company_id),
                UpdateProductRequest {
                    id: product.id(),
                    name: Some(" Diesel S10 ".to_string()),
                    package_grams: None,
                },
            )
            .await
            .unwrap();

        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn the_weight_of_a_seeds_package_is_filled_kept_and_cleared() {
        let company_id = Uuid::now_v7();
        let product = seed(company_id);
        let repository = Arc::new(FakeProductRepository::with(vec![product.clone()]));
        let usecase = UpdateProductUseCase::new(repository.clone());
        let update = async |name: Option<&str>, package_grams: Option<Option<i64>>| {
            usecase
                .handle(
                    &actor(company_id),
                    UpdateProductRequest {
                        id: product.id(),
                        name: name.map(str::to_string),
                        package_grams,
                    },
                )
                .await
                .unwrap()
                .data
                .package_grams()
        };

        assert_eq!(update(None, Some(Some(20_000))).await, Some(20_000));
        assert_eq!(update(Some("Semente Nova"), None).await, Some(20_000));
        assert_eq!(update(None, Some(Some(20_000))).await, Some(20_000));
        assert_eq!(update(None, Some(None)).await, None);

        let weights: Vec<_> = repository
            .actions()
            .into_iter()
            .map(|action| {
                (
                    action.before.unwrap()["package_grams"].as_i64(),
                    action.after.unwrap()["package_grams"].as_i64(),
                )
            })
            .collect();
        assert_eq!(
            weights,
            [
                (None, Some(20_000)),
                (Some(20_000), Some(20_000)),
                (Some(20_000), None)
            ]
        );
    }

    #[tokio::test]
    async fn a_product_that_is_not_a_seed_takes_no_package() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let repository = Arc::new(FakeProductRepository::with(vec![product.clone()]));

        assert!(matches!(
            UpdateProductUseCase::new(repository.clone())
                .handle(
                    &actor(company_id),
                    UpdateProductRequest {
                        id: product.id(),
                        name: None,
                        package_grams: Some(Some(20_000)),
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "package_grams",
                ..
            }))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_the_name_of_another_product() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let repository = Arc::new(FakeProductRepository::with(vec![
            product.clone(),
            urea(company_id),
        ]));

        match UpdateProductUseCase::new(repository.clone())
            .handle(
                &actor(company_id),
                UpdateProductRequest {
                    id: product.id(),
                    name: Some("Ureia 46%".to_string()),
                    package_grams: None,
                },
            )
            .await
        {
            Err(UseCaseError::Conflict { code, .. }) => assert_eq!(code, "product_name_in_use"),
            other => panic!("expected conflict, got {:?}", other.err()),
        }
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_empty_name() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);

        assert!(matches!(
            UpdateProductUseCase::new(Arc::new(FakeProductRepository::with(vec![product.clone()])))
                .handle(
                    &actor(company_id),
                    UpdateProductRequest {
                        id: product.id(),
                        name: Some(" ".to_string()),
                        package_grams: None,
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "name",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_product_of_another_company_is_not_found() {
        let product = diesel(Uuid::now_v7());

        assert!(matches!(
            UpdateProductUseCase::new(Arc::new(FakeProductRepository::with(vec![product.clone()])))
                .handle(
                    &actor(Uuid::now_v7()),
                    UpdateProductRequest {
                        id: product.id(),
                        name: Some("Outro".to_string()),
                        package_grams: None,
                    },
                )
                .await,
            Err(UseCaseError::NotFound("product"))
        ));
    }

    #[tokio::test]
    async fn requires_product_update() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);

        assert!(matches!(
            UpdateProductUseCase::new(Arc::new(FakeProductRepository::with(vec![product.clone()])))
                .handle(
                    &member(company_id, &["product:read"]),
                    UpdateProductRequest {
                        id: product.id(),
                        name: Some("Outro".to_string()),
                        package_grams: None,
                    },
                )
                .await,
            Err(UseCaseError::Forbidden("product:update"))
        ));
    }
}
