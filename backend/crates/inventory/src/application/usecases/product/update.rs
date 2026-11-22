use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::snapshot;
use crate::application::repositories::ProductRepository;
use crate::application::usecases::accepted;
use crate::enterprise::entities::Product;
use crate::enterprise::value_objects::normalize_name;
use crate::enterprise::value_objects::rules::product_name_in_use;

pub(crate) struct UpdateProductRequest {
    pub(crate) id: Uuid,
    pub(crate) name: Option<String>,
}

pub(crate) struct UpdateProductResponse {
    pub(crate) data: Product,
}

pub(crate) struct UpdateProductUseCase {
    product_repository: Arc<dyn ProductRepository>,
}

impl UpdateProductUseCase {
    pub(crate) fn new(product_repository: Arc<dyn ProductRepository>) -> Self {
        Self { product_repository }
    }

    pub(crate) async fn handle(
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
        let before = snapshot(&product);
        let old_name = normalize_name(product.name());
        if let Some(name) = request.name {
            product.rename(&name)?;
        }
        if product.normalized_name() != old_name
            && self
                .product_repository
                .exists_name(actor.company_id(), product.name(), Some(product.id()))
                .await?
        {
            return Err(product_name_in_use().into());
        }

        let action =
            ActionPerformed::new(actor, "inventory.product.update", "product", product.id())
                .before(before)
                .after(snapshot(&product));
        accepted(self.product_repository.update(&product, &action).await?)?;

        Ok(UpdateProductResponse { data: product })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{is_forbidden, owner, restricted, rule_code};
    use crate::enterprise::entities::product::tests::{diesel, soybean};

    #[tokio::test]
    async fn renames_the_product() {
        let fake = FakeInventory::new();
        let product = diesel(Uuid::now_v7());
        fake.add_product(product.clone());

        let updated = UpdateProductUseCase::new(fake.clone())
            .handle(
                &restricted(product.company_id(), &["product:update"]),
                UpdateProductRequest {
                    id: product.id(),
                    name: Some("Diesel do posto".into()),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "Diesel do posto");
        assert_eq!(
            fake.product(product.id()).unwrap().name(),
            "Diesel do posto"
        );
        assert!(fake.actions()[0].before.is_some());
    }

    #[tokio::test]
    async fn rejects_the_name_of_another_product_and_requires_permission() {
        let fake = FakeInventory::new();
        let product = diesel(Uuid::now_v7());
        fake.add_product(product.clone());
        fake.add_product(soybean(product.company_id()));
        let usecase = UpdateProductUseCase::new(fake.clone());

        let taken = usecase
            .handle(
                &owner(product.company_id()),
                UpdateProductRequest {
                    id: product.id(),
                    name: Some("Soja".into()),
                },
            )
            .await;
        let forbidden = usecase
            .handle(
                &restricted(product.company_id(), &["product:read"]),
                UpdateProductRequest {
                    id: product.id(),
                    name: None,
                },
            )
            .await;

        assert_eq!(rule_code(&taken), Some("name_in_use"));
        assert!(is_forbidden(&forbidden));
    }

    #[tokio::test]
    async fn checks_only_a_new_name_ignoring_case_accents_and_punctuation() {
        let fake = FakeInventory::new();
        let product = diesel(Uuid::now_v7());
        let company_id = product.company_id();
        let twin =
            Product::new(company_id, "diesel s10", product.category(), product.unit()).unwrap();
        fake.add_product(product.clone());
        fake.add_product(twin.clone());
        fake.add_product(soybean(company_id));
        let usecase = UpdateProductUseCase::new(fake.clone());
        let rename = |id, name: &str| UpdateProductRequest {
            id,
            name: Some(name.into()),
        };

        let same_name = usecase
            .handle(&owner(company_id), rename(product.id(), "DIESEL-S10"))
            .await;
        let taken = usecase
            .handle(&owner(company_id), rename(twin.id(), "SÓJA"))
            .await;

        assert!(same_name.is_ok());
        assert_eq!(rule_code(&taken), Some("name_in_use"));
    }
}
