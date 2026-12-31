use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{product_json, residue_product_refusal};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::rule;
use crate::enterprise::entities::product::Product;

pub struct RemoveProductRequest {
    pub id: Uuid,
}

pub struct RemoveProductResponse {
    pub data: Product,
}

pub struct RemoveProductUseCase {
    product_repository: Arc<dyn ProductRepository>,
}

impl RemoveProductUseCase {
    pub fn new(product_repository: Arc<dyn ProductRepository>) -> Self {
        Self { product_repository }
    }

    pub async fn handle(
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
        if let Some(grain_name) = self
            .product_repository
            .residue_of(actor.company_id(), product.id())
            .await?
        {
            return Err(residue_product_refusal(&grain_name));
        }
        if self
            .product_repository
            .has_stock(actor.company_id(), product.id())
            .await?
        {
            return Err(rule(
                "product_has_stock",
                "O produto ainda tem estoque. Zere os saldos dele antes de remover.",
            ));
        }

        let before = product_json(&product);
        product.remove();
        let action =
            ActionPerformed::new(actor, "inventory.product.remove", "product", product.id())
                .before(before)
                .after(product_json(&product));
        self.product_repository.save(&product, &action).await?;

        Ok(RemoveProductResponse { data: product })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{diesel, member};

    #[tokio::test]
    async fn removes_a_product_without_stock() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let repository = Arc::new(FakeProductRepository::with(vec![product.clone()]));

        let removed = RemoveProductUseCase::new(repository.clone())
            .handle(
                &member(company_id, &["product:delete"]),
                RemoveProductRequest { id: product.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.is_removed());
        assert!(repository.stored(product.id()).unwrap().is_removed());
        assert_eq!(repository.actions()[0].action, "inventory.product.remove");
    }

    #[tokio::test]
    async fn is_blocked_while_a_balance_is_not_zero() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let repository = Arc::new(
            FakeProductRepository::with(vec![product.clone()]).holding_stock(product.id()),
        );

        assert!(matches!(
            RemoveProductUseCase::new(repository.clone())
                .handle(
                    &member(company_id, &["product:delete"]),
                    RemoveProductRequest { id: product.id() }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "product_has_stock",
                ..
            }))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn refuses_the_residue_product_of_a_grain_and_writes_nothing() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let repository = Arc::new(
            FakeProductRepository::with(vec![product.clone()])
                .residue_of_grain(product.id(), "Milho"),
        );

        let result = RemoveProductUseCase::new(repository.clone())
            .handle(
                &member(company_id, &["product:delete"]),
                RemoveProductRequest { id: product.id() },
            )
            .await;

        let Err(UseCaseError::Domain(DomainError::Rule { code, message })) = result else {
            panic!("expected a rule refusal");
        };
        assert_eq!(code, "product_is_residue_product");
        assert_eq!(
            message,
            "Este produto é o resíduo da limpeza de Milho. Tire-o da página Resíduo da limpeza antes de remover."
        );
        assert!(!repository.stored(product.id()).unwrap().is_removed());
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn requires_product_delete() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);

        assert!(matches!(
            RemoveProductUseCase::new(Arc::new(FakeProductRepository::with(vec![product.clone()])))
                .handle(
                    &member(company_id, &["product:update"]),
                    RemoveProductRequest { id: product.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("product:delete"))
        ));
    }

    #[tokio::test]
    async fn a_product_of_another_company_is_not_found() {
        let product = diesel(Uuid::now_v7());

        assert!(matches!(
            RemoveProductUseCase::new(Arc::new(FakeProductRepository::with(vec![product.clone()])))
                .handle(
                    &member(Uuid::now_v7(), &["product:delete"]),
                    RemoveProductRequest { id: product.id() }
                )
                .await,
            Err(UseCaseError::NotFound("product"))
        ));
    }

    #[tokio::test]
    async fn a_removal_that_finds_stock_committed_meanwhile_is_a_conflict_and_writes_nothing() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let repository = Arc::new(
            FakeProductRepository::with(vec![product.clone()]).with_stock_arriving(product.id()),
        );

        let result = RemoveProductUseCase::new(repository.clone())
            .handle(
                &member(company_id, &["product:delete"]),
                RemoveProductRequest { id: product.id() },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert!(!repository.stored(product.id()).unwrap().is_removed());
        assert!(repository.actions().is_empty());
    }
}
