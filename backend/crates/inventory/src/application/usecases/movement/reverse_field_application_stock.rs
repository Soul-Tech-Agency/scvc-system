use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::events::{
    EventEnvelope, FieldApplicationReversalRejected, FieldApplicationStockReversed, InboxEntry,
};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    INVALID, MOVEMENT_NOT_FOUND, Outcome, PERIOD_CLOSED, movement_action, movement_registered,
};
use crate::application::repositories::traits::movement_repository::{
    MovementRecords, MovementRepository, NegativeBalance, Registration,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::movement::Movement;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub struct ReverseFieldApplicationStockRequest {
    pub application_id: Uuid,
    pub inbox: InboxEntry,
}

pub struct ReverseFieldApplicationStockResponse {
    pub data: Outcome,
}

pub struct ReverseFieldApplicationStockUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
}

impl ReverseFieldApplicationStockUseCase {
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
        request: ReverseFieldApplicationStockRequest,
    ) -> Result<ReverseFieldApplicationStockResponse, UseCaseError> {
        require_system(actor)?;
        let company_id = actor.company_id();

        let exits: Vec<Movement> = self
            .movement_repository
            .find_by_origin(
                company_id,
                MovementOrigin::FieldApplication(request.application_id),
            )
            .await?
            .into_iter()
            .filter(|movement| movement.kind() == MovementKind::Exit)
            .collect();
        if exits.is_empty() {
            return self.reject(actor, &request, MOVEMENT_NOT_FOUND).await;
        }
        let originals: Vec<Movement> = exits
            .into_iter()
            .filter(|exit| exit.reversed_by_id().is_none())
            .collect();
        if originals.is_empty() {
            let event = reversed(actor, &request);
            return self
                .answer(&request, event, Outcome::Registered(Vec::new()))
                .await;
        }

        let Ok(reversals) = originals
            .iter()
            .map(|original| Movement::reversal(original, original.occurred_at()))
            .collect::<Result<Vec<_>, _>>()
        else {
            return self.reject(actor, &request, INVALID).await;
        };
        let product_ids: Vec<Uuid> = originals
            .iter()
            .map(|original| original.first_line().product_id())
            .collect();
        let categories: HashMap<Uuid, &'static str> = self
            .product_repository
            .find_many(company_id, &product_ids)
            .await?
            .iter()
            .map(|product| (product.id(), product.category().category()))
            .collect();
        let Some(categories) = product_ids
            .iter()
            .map(|id| categories.get(id).copied())
            .collect::<Option<Vec<_>>>()
        else {
            return self.reject(actor, &request, INVALID).await;
        };

        let records = |saved: &[Movement], negatives: &[NegativeBalance]| MovementRecords {
            actions: saved
                .iter()
                .map(|reversal| {
                    movement_action(
                        actor,
                        "reverse_field_application_stock",
                        reversal,
                        negatives,
                    )
                })
                .collect(),
            events: saved
                .iter()
                .zip(&originals)
                .zip(&categories)
                .map(|((reversal, original), category)| {
                    movement_registered(actor, reversal, category, Some(original))
                })
                .chain([reversed(actor, &request)])
                .collect(),
        };
        match self
            .movement_repository
            .register(&reversals, Some(&request.inbox), &records)
            .await?
        {
            Registration::Registered(saved, _) => Ok(ReverseFieldApplicationStockResponse {
                data: Outcome::Registered(saved),
            }),
            Registration::Unavailable(_)
            | Registration::InsufficientStock(_)
            | Registration::NegativeUnconfirmed(_)
            | Registration::Overflow(..) => self.reject(actor, &request, INVALID).await,
            Registration::PeriodClosed(_) => self.reject(actor, &request, PERIOD_CLOSED).await,
            Registration::AlreadyProcessed => Ok(ReverseFieldApplicationStockResponse {
                data: Outcome::Duplicate,
            }),
        }
    }

    async fn reject(
        &self,
        actor: &Actor,
        request: &ReverseFieldApplicationStockRequest,
        code: &'static str,
    ) -> Result<ReverseFieldApplicationStockResponse, UseCaseError> {
        let event = EventEnvelope::new(
            actor,
            &FieldApplicationReversalRejected {
                application_id: request.application_id,
                company_id: actor.company_id(),
                code: code.to_string(),
            },
        );
        self.answer(request, event, Outcome::Rejected(code)).await
    }

    async fn answer(
        &self,
        request: &ReverseFieldApplicationStockRequest,
        event: EventEnvelope,
        outcome: Outcome,
    ) -> Result<ReverseFieldApplicationStockResponse, UseCaseError> {
        let answered = self
            .movement_repository
            .answer(&request.inbox, &[event])
            .await?;
        Ok(ReverseFieldApplicationStockResponse {
            data: if answered {
                outcome
            } else {
                Outcome::Duplicate
            },
        })
    }
}

fn reversed(actor: &Actor, request: &ReverseFieldApplicationStockRequest) -> EventEnvelope {
    EventEnvelope::new(
        actor,
        &FieldApplicationStockReversed {
            application_id: request.application_id,
            company_id: actor.company_id(),
        },
    )
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::events::MovementRegistered;

    use super::*;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{
        decode, diesel, inbox, soybean_harvest, system, urea,
    };
    use crate::application::usecases::movement::post_field_application_stock::{
        FieldApplicationItemInput, PostFieldApplicationStockRequest,
        PostFieldApplicationStockUseCase,
    };
    use crate::enterprise::entities::product::Product;

    struct Farm {
        company_id: Uuid,
        diesel: Product,
        urea: Product,
        movements: Arc<FakeMovementRepository>,
        usecase: ReverseFieldApplicationStockUseCase,
    }

    async fn posted() -> (Farm, Uuid) {
        let company_id = Uuid::now_v7();
        let (diesel, urea) = (diesel(company_id), urea(company_id));
        let harvest = soybean_harvest(company_id);
        let products = vec![diesel.clone(), urea.clone()];
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_products(&products)
                .with_harvests(std::slice::from_ref(&harvest))
                .with_balance((company_id, diesel.id(), None, None), 30_000, 150_000)
                .with_balance((company_id, urea.id(), None, None), 5_000, 1_100),
        );
        let application_id = Uuid::now_v7();
        PostFieldApplicationStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(products.clone())),
            Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
            movements.clone(),
        )
        .handle(
            &system(company_id),
            PostFieldApplicationStockRequest {
                application_id,
                harvest_id: harvest.id(),
                occurred_at: Utc::now(),
                items: vec![
                    FieldApplicationItemInput {
                        product_id: diesel.id(),
                        quantity: 10_000,
                    },
                    FieldApplicationItemInput {
                        product_id: urea.id(),
                        quantity: 1_000,
                    },
                ],
                inbox: inbox("inventory.FieldApplicationStockRequested"),
            },
        )
        .await
        .unwrap();
        let usecase = ReverseFieldApplicationStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(products)),
        );
        (
            Farm {
                company_id,
                diesel,
                urea,
                movements,
                usecase,
            },
            application_id,
        )
    }

    async fn reverse(farm: &Farm, application_id: Uuid) -> Outcome {
        farm.usecase
            .handle(
                &system(farm.company_id),
                ReverseFieldApplicationStockRequest {
                    application_id,
                    inbox: inbox("inventory.FieldApplicationReversalRequested"),
                },
            )
            .await
            .unwrap()
            .data
    }

    #[tokio::test]
    async fn returns_every_product_with_the_cost_it_left_with() {
        let (farm, application_id) = posted().await;
        let before = farm.movements.events().len();

        let Outcome::Registered(reversals) = reverse(&farm, application_id).await else {
            panic!("expected reversals")
        };

        assert_eq!(reversals.len(), 2);
        assert!(
            reversals
                .iter()
                .all(|reversal| reversal.kind() == MovementKind::Reversal)
        );
        assert_eq!(
            farm.movements
                .balance((farm.company_id, farm.diesel.id(), None, None)),
            (30_000, 150_000)
        );
        assert_eq!(
            farm.movements
                .balance((farm.company_id, farm.urea.id(), None, None)),
            (5_000, 1_100)
        );
        let events = &farm.movements.events()[before..];
        assert_eq!(events.len(), 3);
        let registered: MovementRegistered = decode(&events[0]);
        assert!(registered.reverses_id.is_some());
        let answer: FieldApplicationStockReversed = decode(&events[2]);
        assert_eq!(answer.application_id, application_id);
    }

    #[tokio::test]
    async fn an_application_already_reversed_is_answered_and_nothing_is_written() {
        let (farm, application_id) = posted().await;
        reverse(&farm, application_id).await;
        let stored = farm.movements.stored().len();

        let outcome = reverse(&farm, application_id).await;

        assert_eq!(outcome, Outcome::Registered(Vec::new()));
        assert_eq!(farm.movements.stored().len(), stored);
        let answer: FieldApplicationStockReversed = decode(farm.movements.events().last().unwrap());
        assert_eq!(answer.application_id, application_id);
    }

    #[tokio::test]
    async fn an_application_without_exits_is_rejected_with_movement_not_found() {
        let (farm, _) = posted().await;
        let unknown = Uuid::now_v7();

        assert_eq!(
            reverse(&farm, unknown).await,
            Outcome::Rejected(MOVEMENT_NOT_FOUND)
        );
        let rejected: FieldApplicationReversalRejected =
            decode(farm.movements.events().last().unwrap());
        assert_eq!(rejected.application_id, unknown);
        assert_eq!(rejected.code, "movement_not_found");
    }
}
