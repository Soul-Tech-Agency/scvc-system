use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Outcome, insufficient_stock, movement_action, movement_registered, not_after_now};
use crate::application::repositories::traits::movement_repository::{
    MovementRecords, MovementRepository, Registration,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub struct InputPurchaseItemInput {
    pub product_id: Uuid,
    pub quantity: i64,
    pub cost: i64,
}

pub struct RegisterInputPurchaseEntriesRequest {
    pub input_purchase_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub items: Vec<InputPurchaseItemInput>,
    pub inbox: InboxEntry,
}

pub struct RegisterInputPurchaseEntriesResponse {
    pub data: Outcome,
}

pub struct RegisterInputPurchaseEntriesUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
}

impl RegisterInputPurchaseEntriesUseCase {
    pub fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterInputPurchaseEntriesRequest,
    ) -> Result<RegisterInputPurchaseEntriesResponse, UseCaseError> {
        require_system(actor)?;
        let company_id = actor.company_id();

        if request.items.is_empty() {
            let answered = self.movement_repository.answer(&request.inbox, &[]).await?;
            return Ok(RegisterInputPurchaseEntriesResponse {
                data: if answered {
                    Outcome::Registered(Vec::new())
                } else {
                    Outcome::Duplicate
                },
            });
        }

        let ids: Vec<Uuid> = request.items.iter().map(|item| item.product_id).collect();
        let products: HashMap<Uuid, _> = self
            .product_repository
            .find_many(company_id, &ids)
            .await?
            .into_iter()
            .map(|product| (product.id(), product))
            .collect();
        let occurred_at = not_after_now(request.occurred_at);
        let mut entries = Vec::with_capacity(request.items.len());
        let mut categories = Vec::with_capacity(request.items.len());
        for item in &request.items {
            let product = products
                .get(&item.product_id)
                .ok_or(UseCaseError::NotFound("product"))?;
            let cost = if product.is_grain() { 0 } else { item.cost };
            entries.push(Movement::new(MovementDraft {
                company_id,
                kind: MovementKind::Entry,
                origin: MovementOrigin::InputPurchase(request.input_purchase_id),
                transfer_purpose: None,
                reason: None,
                counterparty_id: None,
                used_in_harvest_id: None,
                occurred_at,
                lines: vec![MovementLine::new(
                    company_id,
                    product.id(),
                    None,
                    None,
                    item.quantity,
                    LineCost::Known(cost),
                )],
            })?);
            categories.push(product.category().category());
        }

        let records = |saved: &[Movement]| MovementRecords {
            actions: saved
                .iter()
                .map(|entry| movement_action(actor, "register_input_purchase_entries", entry))
                .collect(),
            events: saved
                .iter()
                .zip(&categories)
                .map(|(entry, category)| movement_registered(actor, entry, category, None))
                .collect(),
        };
        Ok(RegisterInputPurchaseEntriesResponse {
            data: match self
                .movement_repository
                .register(&entries, Some(&request.inbox), &records)
                .await?
            {
                Registration::Registered(saved) => Outcome::Registered(saved),
                Registration::AlreadyProcessed => Outcome::Duplicate,
                Registration::InsufficientStock => return Err(insufficient_stock()),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::MovementRegistered;

    use super::*;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{decode, diesel, inbox, member, system, urea};

    fn request(items: Vec<InputPurchaseItemInput>) -> RegisterInputPurchaseEntriesRequest {
        RegisterInputPurchaseEntriesRequest {
            input_purchase_id: Uuid::now_v7(),
            occurred_at: Utc::now(),
            items,
            inbox: inbox("inventory.InputPurchaseRegistered"),
        }
    }

    #[tokio::test]
    async fn registers_one_entry_per_item_in_the_company_stock_even_for_a_removed_product() {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let mut urea = urea(company_id);
        urea.remove();
        let movements = Arc::new(FakeMovementRepository::default());
        let request = request(vec![
            InputPurchaseItemInput {
                product_id: diesel.id(),
                quantity: 2_000_000,
                cost: 1_200_000,
            },
            InputPurchaseItemInput {
                product_id: urea.id(),
                quantity: 5_000_000,
                cost: 1_100_000,
            },
        ]);
        let purchase_id = request.input_purchase_id;

        let outcome = RegisterInputPurchaseEntriesUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![
                diesel.clone(),
                urea.clone(),
            ])),
        )
        .handle(&system(company_id), request)
        .await
        .unwrap()
        .data;

        let Outcome::Registered(entries) = outcome else {
            panic!("expected entries")
        };
        assert_eq!(entries.len(), 2);
        assert!(
            entries
                .iter()
                .all(|entry| entry.origin() == MovementOrigin::InputPurchase(purchase_id))
        );
        assert_eq!(
            movements.balance((company_id, diesel.id(), None, None)),
            (2_000_000, 1_200_000)
        );
        assert_eq!(
            movements.balance((company_id, urea.id(), None, None)),
            (5_000_000, 1_100_000)
        );
        let events: Vec<MovementRegistered> = movements.events().iter().map(decode).collect();
        assert!(
            events
                .iter()
                .all(|event| event.input_purchase_id == Some(purchase_id))
        );
        assert_eq!(movements.actions().len(), 2);
    }

    #[tokio::test]
    async fn the_same_event_twice_registers_once() {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let movements = Arc::new(FakeMovementRepository::default());
        let usecase = RegisterInputPurchaseEntriesUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![diesel.clone()])),
        );
        let first = request(vec![InputPurchaseItemInput {
            product_id: diesel.id(),
            quantity: 10,
            cost: 5,
        }]);
        let again = RegisterInputPurchaseEntriesRequest {
            input_purchase_id: first.input_purchase_id,
            occurred_at: first.occurred_at,
            items: vec![InputPurchaseItemInput {
                product_id: diesel.id(),
                quantity: 10,
                cost: 5,
            }],
            inbox: first.inbox,
        };

        usecase.handle(&system(company_id), first).await.unwrap();

        assert_eq!(
            usecase
                .handle(&system(company_id), again)
                .await
                .unwrap()
                .data,
            Outcome::Duplicate
        );
        assert_eq!(
            movements.balance((company_id, diesel.id(), None, None)),
            (10, 5)
        );
    }

    #[tokio::test]
    async fn a_product_that_never_existed_in_the_company_fails_for_a_retry() {
        let company_id = Uuid::now_v7();
        let elsewhere = diesel(Uuid::now_v7());

        assert!(matches!(
            RegisterInputPurchaseEntriesUseCase::new(
                Arc::new(FakeMovementRepository::default()),
                Arc::new(FakeProductRepository::with(vec![elsewhere.clone()])),
            )
            .handle(
                &system(company_id),
                request(vec![InputPurchaseItemInput {
                    product_id: elsewhere.id(),
                    quantity: 10,
                    cost: 5
                }])
            )
            .await,
            Err(UseCaseError::NotFound("product"))
        ));
    }

    #[tokio::test]
    async fn only_the_system_registers_input_purchases() {
        assert!(matches!(
            RegisterInputPurchaseEntriesUseCase::new(
                Arc::new(FakeMovementRepository::default()),
                Arc::new(FakeProductRepository::default()),
            )
            .handle(
                &member(Uuid::now_v7(), &["movement:create"]),
                request(Vec::new())
            )
            .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
