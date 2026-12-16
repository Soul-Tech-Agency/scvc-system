use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, EventEnvelope, ProductPurged};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{product_json, residue_mark_refusal, residue_product_refusal};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::rule;
use crate::enterprise::entities::product::Product;

pub struct PurgeProductRequest {
    pub id: Uuid,
}

pub struct PurgeProductResponse {
    pub data: Product,
}

pub struct PurgeProductUseCase {
    product_repository: Arc<dyn ProductRepository>,
}

impl PurgeProductUseCase {
    pub fn new(product_repository: Arc<dyn ProductRepository>) -> Self {
        Self { product_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeProductRequest,
    ) -> Result<PurgeProductResponse, UseCaseError> {
        actor.require_owner()?;

        let product = self
            .product_repository
            .find_any(actor.company_id(), request.id)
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
            .is_residue_product(actor.company_id(), product.id())
            .await?
        {
            return Err(residue_mark_refusal());
        }
        if self
            .product_repository
            .in_use(actor.company_id(), product.id())
            .await?
        {
            return Err(rule(
                "product_in_use",
                "O produto já está em movimentos de estoque e não pode ser apagado.",
            ));
        }

        let action =
            ActionPerformed::new(actor, "inventory.product.purge", "product", product.id())
                .before(product_json(&product));
        let event = EventEnvelope::new(
            actor,
            &ProductPurged {
                product_id: product.id(),
                company_id: product.company_id(),
            },
        );
        self.product_repository
            .purge(&product, &action, &[event])
            .await?;

        Ok(PurgeProductResponse { data: product })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{decode, diesel, member, owner};

    #[tokio::test]
    async fn purges_a_removed_or_active_product_and_publishes_product_purged() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let mut removed = diesel(company_id);
        removed.remove();
        let repository = Arc::new(FakeProductRepository::with(vec![
            product.clone(),
            removed.clone(),
        ]));
        let usecase = PurgeProductUseCase::new(repository.clone());

        for target in [&product, &removed] {
            let purged = usecase
                .handle(&owner(company_id), PurgeProductRequest { id: target.id() })
                .await
                .unwrap()
                .data;
            assert_eq!(&purged, target);
            assert!(repository.stored(target.id()).is_none());
        }

        let event: ProductPurged = decode(&repository.events()[0]);
        assert_eq!(event.product_id, product.id());
        assert_eq!(event.company_id, company_id);
        let action = &repository.actions()[0];
        assert_eq!(action.action, "inventory.product.purge");
        assert!(action.after.is_none());
    }

    #[tokio::test]
    async fn refuses_a_product_in_a_movement_line() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let repository =
            Arc::new(FakeProductRepository::with(vec![product.clone()]).used(product.id()));

        assert!(matches!(
            PurgeProductUseCase::new(repository.clone())
                .handle(&owner(company_id), PurgeProductRequest { id: product.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "product_in_use",
                ..
            }))
        ));
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn refuses_the_residue_product_of_a_grain() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let repository = Arc::new(
            FakeProductRepository::with(vec![product.clone()])
                .residue_of_grain(product.id(), "Soja"),
        );

        assert!(matches!(
            PurgeProductUseCase::new(repository.clone())
                .handle(&owner(company_id), PurgeProductRequest { id: product.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "product_is_residue_product",
                ..
            }))
        ));
        assert!(repository.stored(product.id()).is_some());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn refuses_a_product_still_marked_as_residue_with_no_grain_pointing_to_it() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let repository = Arc::new(
            FakeProductRepository::with(vec![product.clone()]).marked_as_residue(product.id()),
        );

        assert!(matches!(
            PurgeProductUseCase::new(repository.clone())
                .handle(&owner(company_id), PurgeProductRequest { id: product.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "product_is_residue_product",
                ..
            }))
        ));
        assert!(repository.stored(product.id()).is_some());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn only_the_owner_purges() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);

        assert!(matches!(
            PurgeProductUseCase::new(Arc::new(FakeProductRepository::with(vec![product.clone()])))
                .handle(
                    &member(company_id, &["product:delete"]),
                    PurgeProductRequest { id: product.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }

    #[tokio::test]
    async fn a_product_of_another_company_is_not_found() {
        let product = diesel(Uuid::now_v7());

        assert!(matches!(
            PurgeProductUseCase::new(Arc::new(FakeProductRepository::with(vec![product.clone()])))
                .handle(
                    &owner(Uuid::now_v7()),
                    PurgeProductRequest { id: product.id() }
                )
                .await,
            Err(UseCaseError::NotFound("product"))
        ));
    }
}
