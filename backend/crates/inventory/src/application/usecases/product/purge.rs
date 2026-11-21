use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, EventEnvelope, ProductPurged};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::snapshot;
use crate::application::repositories::ProductRepository;
use crate::application::usecases::accepted;
use crate::enterprise::entities::Product;

pub(crate) struct PurgeProductRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct PurgeProductResponse {
    pub(crate) data: Product,
}

pub(crate) struct PurgeProductUseCase {
    product_repository: Arc<dyn ProductRepository>,
}

impl PurgeProductUseCase {
    pub(crate) fn new(product_repository: Arc<dyn ProductRepository>) -> Self {
        Self { product_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: PurgeProductRequest,
    ) -> Result<PurgeProductResponse, UseCaseError> {
        actor.require_owner()?;

        let product = self
            .product_repository
            .find_including_removed(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("product"))?;

        let action =
            ActionPerformed::new(actor, "inventory.product.purge", "product", product.id())
                .before(snapshot(&product));
        let event = EventEnvelope::new(
            actor,
            &ProductPurged {
                product_id: product.id(),
                company_id: actor.company_id(),
            },
        );
        accepted(
            self.product_repository
                .purge(&product, &action, &[event])
                .await?,
        )?;

        Ok(PurgeProductResponse { data: product })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::{is_forbidden, owner, restricted, rule_code};
    use crate::enterprise::entities::Movement;
    use crate::enterprise::entities::movement::tests::{draft, line};
    use crate::enterprise::entities::product::tests::diesel;

    #[tokio::test]
    async fn purges_a_removed_product_and_publishes_product_purged() {
        let fake = FakeInventory::new();
        let mut product = diesel(Uuid::now_v7());
        product.remove(Utc::now());
        fake.add_product(product.clone());

        PurgeProductUseCase::new(fake.clone())
            .handle(
                &owner(product.company_id()),
                PurgeProductRequest { id: product.id() },
            )
            .await
            .unwrap();

        assert!(fake.product(product.id()).is_none());
        let event = &fake.events()[0];
        assert_eq!(event.event_type, "ProductPurged");
        assert_eq!(
            event.decode::<ProductPurged>().unwrap().product_id,
            product.id()
        );
    }

    #[tokio::test]
    async fn only_the_owner_purges_and_never_a_product_in_a_movement() {
        let fake = FakeInventory::new();
        let product = diesel(Uuid::now_v7());
        fake.add_product(product.clone());
        fake.state().movements.push(
            Movement::new(
                draft(
                    MovementKind::Entry,
                    vec![line(product.company_id(), product.id(), 5)],
                ),
                Utc::now(),
            )
            .unwrap(),
        );
        let usecase = PurgeProductUseCase::new(fake.clone());

        let forbidden = usecase
            .handle(
                &restricted(product.company_id(), &["product:delete"]),
                PurgeProductRequest { id: product.id() },
            )
            .await;
        let in_use = usecase
            .handle(
                &owner(product.company_id()),
                PurgeProductRequest { id: product.id() },
            )
            .await;

        assert!(is_forbidden(&forbidden));
        assert_eq!(rule_code(&in_use), Some("product_in_use"));
        assert!(fake.product(product.id()).is_some());
        assert!(fake.events().is_empty());
    }
}
