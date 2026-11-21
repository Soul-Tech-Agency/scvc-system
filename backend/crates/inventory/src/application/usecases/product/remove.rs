use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::snapshot;
use crate::application::repositories::ProductRepository;
use crate::application::usecases::accepted;
use crate::enterprise::entities::Product;

pub(crate) struct RemoveProductRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct RemoveProductResponse {
    pub(crate) data: Product,
}

pub(crate) struct RemoveProductUseCase {
    product_repository: Arc<dyn ProductRepository>,
}

impl RemoveProductUseCase {
    pub(crate) fn new(product_repository: Arc<dyn ProductRepository>) -> Self {
        Self { product_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RemoveProductRequest,
    ) -> Result<RemoveProductResponse, UseCaseError> {
        actor.require("product:delete")?;

        let mut product = self
            .product_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("product"))?;
        let before = snapshot(&product);
        product.remove(Utc::now());

        let action =
            ActionPerformed::new(actor, "inventory.product.remove", "product", product.id())
                .before(before)
                .after(snapshot(&product));
        accepted(self.product_repository.remove(&product, &action).await?)?;

        Ok(RemoveProductResponse { data: product })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{is_forbidden, restricted, rule_code};
    use crate::enterprise::entities::product::tests::diesel;
    use crate::enterprise::entities::stock_balance::BalanceAddress;

    fn address(product: &Product) -> BalanceAddress {
        BalanceAddress {
            company_id: product.company_id(),
            product_id: product.id(),
            owner_id: None,
            harvest_id: None,
        }
    }

    #[tokio::test]
    async fn removes_a_product_without_stock() {
        let fake = FakeInventory::new();
        let product = diesel(Uuid::now_v7());
        fake.add_product(product.clone());
        fake.set_balance(address(&product), 0, 0);

        let removed = RemoveProductUseCase::new(fake.clone())
            .handle(
                &restricted(product.company_id(), &["product:delete"]),
                RemoveProductRequest { id: product.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.deleted_at().is_some());
        assert!(fake.product(product.id()).unwrap().deleted_at().is_some());
    }

    #[tokio::test]
    async fn is_blocked_while_a_balance_is_not_zero() {
        let fake = FakeInventory::new();
        let product = diesel(Uuid::now_v7());
        fake.add_product(product.clone());
        fake.set_balance(address(&product), 1, 10);
        let usecase = RemoveProductUseCase::new(fake.clone());

        let blocked = usecase
            .handle(
                &restricted(product.company_id(), &["product:delete"]),
                RemoveProductRequest { id: product.id() },
            )
            .await;
        let forbidden = usecase
            .handle(
                &restricted(product.company_id(), &["product:update"]),
                RemoveProductRequest { id: product.id() },
            )
            .await;

        assert_eq!(rule_code(&blocked), Some("product_has_stock"));
        assert!(fake.product(product.id()).unwrap().deleted_at().is_none());
        assert!(is_forbidden(&forbidden));
    }
}
