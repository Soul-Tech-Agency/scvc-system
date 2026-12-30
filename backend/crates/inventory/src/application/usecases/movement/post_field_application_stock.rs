use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{
    EventEnvelope, FieldApplicationItemCost, FieldApplicationStockPosted,
    FieldApplicationStockRejected, InboxEntry,
};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    HARVEST_NOT_FOUND, INSUFFICIENT_STOCK, INVALID, Outcome, PERIOD_CLOSED, PRODUCT_NOT_FOUND,
    movement_action, movement_registered, not_after_now, unavailable_code,
};
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    MovementRecords, MovementRepository, NegativeBalance, Registration,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::repositories::traits::stock_balance_repository::StockBalanceRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub const PRODUCT_IS_GRAIN: &str = "product_is_grain";

pub struct FieldApplicationItemInput {
    pub product_id: Uuid,
    pub quantity: i64,
}

pub struct PostFieldApplicationStockRequest {
    pub application_id: Uuid,
    pub harvest_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub items: Vec<FieldApplicationItemInput>,
    pub inbox: InboxEntry,
}

pub struct PostFieldApplicationStockResponse {
    pub data: Outcome,
}

pub struct PostFieldApplicationStockUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    stock_balance_repository: Arc<dyn StockBalanceRepository>,
}

impl PostFieldApplicationStockUseCase {
    pub fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        stock_balance_repository: Arc<dyn StockBalanceRepository>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
            harvest_repository,
            stock_balance_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PostFieldApplicationStockRequest,
    ) -> Result<PostFieldApplicationStockResponse, UseCaseError> {
        require_system(actor)?;
        let company_id = actor.company_id();
        let origin = MovementOrigin::FieldApplication(request.application_id);

        let existing: Vec<Movement> = self
            .movement_repository
            .find_by_origin(company_id, origin)
            .await?
            .into_iter()
            .filter(|movement| {
                movement.kind() == MovementKind::Exit && movement.reversed_by_id().is_none()
            })
            .collect();
        if !existing.is_empty() {
            let answer = posted(actor, &request, &existing);
            return self
                .answer(&request, answer, Outcome::Registered(existing))
                .await;
        }

        if let Some(item) = request.items.iter().find(|item| item.quantity <= 0) {
            return self
                .reject(actor, &request, INVALID, Some(item.product_id))
                .await;
        }
        if request.items.is_empty() {
            return self.reject(actor, &request, INVALID, None).await;
        }
        let ids: Vec<Uuid> = request.items.iter().map(|item| item.product_id).collect();
        let found = self.product_repository.find_many(company_id, &ids).await?;
        let mut products: Vec<&Product> = Vec::with_capacity(ids.len());
        for id in &ids {
            let Some(product) = found
                .iter()
                .find(|product| product.id() == *id && product.deleted_at().is_none())
            else {
                return self
                    .reject(actor, &request, PRODUCT_NOT_FOUND, Some(*id))
                    .await;
            };
            if product.is_grain() {
                return self
                    .reject(actor, &request, PRODUCT_IS_GRAIN, Some(*id))
                    .await;
            }
            products.push(product);
        }
        if self
            .harvest_repository
            .find_by_id(company_id, request.harvest_id)
            .await?
            .is_none()
        {
            return self.reject(actor, &request, HARVEST_NOT_FOUND, None).await;
        }

        let occurred_at = not_after_now(request.occurred_at);
        let mut exits = Vec::with_capacity(request.items.len());
        for item in &request.items {
            let Ok(exit) = Movement::new(MovementDraft {
                company_id,
                kind: MovementKind::Exit,
                origin,
                transfer_purpose: None,
                reason: None,
                counterparty_id: None,
                used_in_harvest_id: Some(request.harvest_id),
                occurred_at,
                lines: vec![MovementLine::new(
                    company_id,
                    item.product_id,
                    None,
                    None,
                    -item.quantity,
                    LineCost::Average,
                )],
            }) else {
                return self
                    .reject(actor, &request, INVALID, Some(item.product_id))
                    .await;
            };
            exits.push(exit);
        }

        let records = |saved: &[Movement], negatives: &[NegativeBalance]| MovementRecords {
            actions: saved
                .iter()
                .map(|movement| {
                    movement_action(actor, "post_field_application_stock", movement, negatives)
                })
                .collect(),
            events: saved
                .iter()
                .zip(&products)
                .map(|(movement, product)| {
                    movement_registered(actor, movement, product.category().category(), None)
                })
                .chain([posted(actor, &request, saved)])
                .collect(),
        };
        match self
            .movement_repository
            .register(&exits, Some(&request.inbox), &records)
            .await?
        {
            Registration::Registered(saved, _) => Ok(PostFieldApplicationStockResponse {
                data: Outcome::Registered(saved),
            }),
            Registration::Unavailable(entity) => {
                self.reject(actor, &request, unavailable_code(entity), None)
                    .await
            }
            Registration::InsufficientStock(_) | Registration::NegativeUnconfirmed(_) => {
                let product_id = self.short_product(company_id, &request).await?;
                self.reject(actor, &request, INSUFFICIENT_STOCK, product_id)
                    .await
            }
            Registration::Overflow(..) => self.reject(actor, &request, INVALID, None).await,
            Registration::PeriodClosed(_) => {
                self.reject(actor, &request, PERIOD_CLOSED, None).await
            }
            Registration::AlreadyProcessed => Ok(PostFieldApplicationStockResponse {
                data: Outcome::Duplicate,
            }),
        }
    }

    async fn short_product(
        &self,
        company_id: Uuid,
        request: &PostFieldApplicationStockRequest,
    ) -> Result<Option<Uuid>, UseCaseError> {
        for item in &request.items {
            let balances = self
                .stock_balance_repository
                .quantities_by_harvest(company_id, item.product_id, None)
                .await?;
            if balances.get(&None).copied().unwrap_or_default() < item.quantity {
                return Ok(Some(item.product_id));
            }
        }
        Ok(None)
    }

    async fn reject(
        &self,
        actor: &Actor,
        request: &PostFieldApplicationStockRequest,
        code: &'static str,
        product_id: Option<Uuid>,
    ) -> Result<PostFieldApplicationStockResponse, UseCaseError> {
        let event = EventEnvelope::new(
            actor,
            &FieldApplicationStockRejected {
                application_id: request.application_id,
                company_id: actor.company_id(),
                code: code.to_string(),
                product_id,
            },
        );
        self.answer(request, event, Outcome::Rejected(code)).await
    }

    async fn answer(
        &self,
        request: &PostFieldApplicationStockRequest,
        event: EventEnvelope,
        outcome: Outcome,
    ) -> Result<PostFieldApplicationStockResponse, UseCaseError> {
        let answered = self
            .movement_repository
            .answer(&request.inbox, &[event])
            .await?;
        Ok(PostFieldApplicationStockResponse {
            data: if answered {
                outcome
            } else {
                Outcome::Duplicate
            },
        })
    }
}

fn posted(
    actor: &Actor,
    request: &PostFieldApplicationStockRequest,
    exits: &[Movement],
) -> EventEnvelope {
    EventEnvelope::new(
        actor,
        &FieldApplicationStockPosted {
            application_id: request.application_id,
            company_id: actor.company_id(),
            items: exits
                .iter()
                .map(|exit| {
                    let line = exit.first_line();
                    FieldApplicationItemCost {
                        product_id: line.product_id(),
                        movement_id: exit.id(),
                        cost: line.cost().known().map_or(0, |cost| -cost),
                    }
                })
                .collect(),
        },
    )
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::MovementRegistered;

    use super::*;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{
        decode, diesel, inbox, soybean, soybean_harvest, system, urea,
    };
    use crate::enterprise::entities::harvest::Harvest;

    struct Farm {
        company_id: Uuid,
        diesel: Product,
        urea: Product,
        harvest: Harvest,
        movements: Arc<FakeMovementRepository>,
        usecase: PostFieldApplicationStockUseCase,
    }

    fn farm_with(products: Vec<Product>, balances: &[(usize, i64, i64)]) -> Farm {
        let company_id = products[0].company_id();
        let harvest = soybean_harvest(company_id);
        let mut movements = FakeMovementRepository::default()
            .with_products(&products)
            .with_harvests(std::slice::from_ref(&harvest));
        for (index, quantity, value) in balances {
            movements = movements.with_balance(
                (company_id, products[*index].id(), None, None),
                *quantity,
                *value,
            );
        }
        let movements = Arc::new(movements);
        let usecase = PostFieldApplicationStockUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(products.clone())),
            Arc::new(FakeHarvestRepository::with(vec![harvest.clone()])),
            movements.clone(),
        );
        Farm {
            company_id,
            diesel: products[0].clone(),
            urea: products[1].clone(),
            harvest,
            movements,
            usecase,
        }
    }

    fn farm() -> Farm {
        let company_id = Uuid::now_v7();
        farm_with(
            vec![diesel(company_id), urea(company_id)],
            &[(0, 30_000, 150_000), (1, 5_000, 1_100)],
        )
    }

    fn item(product: &Product, quantity: i64) -> FieldApplicationItemInput {
        FieldApplicationItemInput {
            product_id: product.id(),
            quantity,
        }
    }

    fn request(
        farm: &Farm,
        items: Vec<FieldApplicationItemInput>,
    ) -> PostFieldApplicationStockRequest {
        PostFieldApplicationStockRequest {
            application_id: Uuid::now_v7(),
            harvest_id: farm.harvest.id(),
            occurred_at: "2025-11-10T03:00:00Z".parse().unwrap(),
            items,
            inbox: inbox("inventory.FieldApplicationStockRequested"),
        }
    }

    async fn post(farm: &Farm, request: PostFieldApplicationStockRequest) -> Outcome {
        farm.usecase
            .handle(&system(farm.company_id), request)
            .await
            .unwrap()
            .data
    }

    fn rejection(farm: &Farm) -> FieldApplicationStockRejected {
        let events = farm.movements.events();
        assert_eq!(events.len(), 1);
        decode(&events[0])
    }

    #[tokio::test]
    async fn takes_each_item_out_of_the_own_stock_at_its_average_cost_used_in_the_harvest() {
        let farm = farm();
        let request = request(
            &farm,
            vec![item(&farm.diesel, 10_000), item(&farm.urea, 1_000)],
        );
        let application_id = request.application_id;
        let occurred_at = request.occurred_at;

        let Outcome::Registered(exits) = post(&farm, request).await else {
            panic!("expected exits")
        };

        assert_eq!(exits.len(), 2);
        for exit in &exits {
            assert_eq!(exit.kind(), MovementKind::Exit);
            assert_eq!(
                exit.origin(),
                MovementOrigin::FieldApplication(application_id)
            );
            assert_eq!(exit.used_in_harvest_id(), Some(farm.harvest.id()));
            assert_eq!(exit.occurred_at(), occurred_at);
            assert_eq!(exit.first_line().owner_id(), None);
            assert_eq!(exit.first_line().harvest_id(), None);
        }
        assert_eq!(
            farm.movements
                .balance((farm.company_id, farm.diesel.id(), None, None)),
            (20_000, 100_000)
        );
        let events = farm.movements.events();
        assert_eq!(events.len(), 3);
        let registered: MovementRegistered = decode(&events[0]);
        assert_eq!(registered.category, "fuel");
        let posted: FieldApplicationStockPosted = decode(&events[2]);
        assert_eq!(posted.application_id, application_id);
        assert_eq!(
            posted.items,
            vec![
                FieldApplicationItemCost {
                    product_id: farm.diesel.id(),
                    movement_id: exits[0].id(),
                    cost: 50_000,
                },
                FieldApplicationItemCost {
                    product_id: farm.urea.id(),
                    movement_id: exits[1].id(),
                    cost: 220,
                },
            ]
        );
        assert_eq!(
            farm.movements.actions()[0].action,
            "inventory.movement.post_field_application_stock"
        );
    }

    #[tokio::test]
    async fn a_future_start_leaves_the_stock_now() {
        let farm = farm();
        let request = PostFieldApplicationStockRequest {
            occurred_at: Utc::now() + chrono::Duration::days(3),
            ..request(&farm, vec![item(&farm.diesel, 1_000)])
        };

        let Outcome::Registered(exits) = post(&farm, request).await else {
            panic!("expected exits")
        };

        assert!(exits[0].occurred_at() <= Utc::now());
    }

    #[tokio::test]
    async fn one_item_short_takes_nothing_and_rejects_naming_that_product() {
        let farm = farm();
        let request = request(
            &farm,
            vec![item(&farm.diesel, 10_000), item(&farm.urea, 6_000)],
        );

        let outcome = post(&farm, request).await;

        assert_eq!(outcome, Outcome::Rejected(INSUFFICIENT_STOCK));
        assert!(farm.movements.stored().is_empty());
        assert_eq!(
            farm.movements
                .balance((farm.company_id, farm.diesel.id(), None, None)),
            (30_000, 150_000)
        );
        let rejected = rejection(&farm);
        assert_eq!(rejected.code, "insufficient_stock");
        assert_eq!(rejected.product_id, Some(farm.urea.id()));
    }

    #[tokio::test]
    async fn a_grain_a_missing_product_a_quantity_not_positive_or_a_missing_harvest_is_rejected() {
        let company_id = Uuid::now_v7();
        let grain = soybean(company_id);
        let mut removed = urea(company_id);
        removed.remove();
        let cases: Vec<(Vec<Product>, usize, i64, bool, &str)> = vec![
            (
                vec![diesel(company_id), grain.clone()],
                1,
                10,
                true,
                "product_is_grain",
            ),
            (
                vec![diesel(company_id), removed.clone()],
                1,
                10,
                true,
                "product_not_found",
            ),
            (
                vec![diesel(company_id), urea(company_id)],
                1,
                0,
                true,
                "invalid",
            ),
            (
                vec![diesel(company_id), urea(company_id)],
                1,
                10,
                false,
                "harvest_not_found",
            ),
        ];

        for (products, index, quantity, known_harvest, code) in cases {
            let farm = farm_with(products.clone(), &[(0, 1_000, 0), (1, 1_000, 0)]);
            let mut request = request(
                &farm,
                vec![item(&products[0], 10), item(&products[index], quantity)],
            );
            if !known_harvest {
                request.harvest_id = Uuid::now_v7();
            }

            assert_eq!(
                post(&farm, request).await,
                Outcome::Rejected(code),
                "{code}"
            );
            assert!(farm.movements.stored().is_empty());
            let rejected = rejection(&farm);
            assert_eq!(rejected.code, code);
            assert_eq!(
                rejected.product_id,
                known_harvest.then_some(products[index].id())
            );
        }
    }

    #[tokio::test]
    async fn an_application_already_posted_is_answered_with_its_exits_and_writes_nothing_else() {
        let farm = farm();
        let first = request(&farm, vec![item(&farm.diesel, 10_000)]);
        let application_id = first.application_id;
        let Outcome::Registered(exits) = post(&farm, first).await else {
            panic!("expected exits")
        };
        let again = PostFieldApplicationStockRequest {
            application_id,
            ..request(&farm, vec![item(&farm.diesel, 10_000)])
        };

        assert!(matches!(post(&farm, again).await, Outcome::Registered(_)));

        assert_eq!(farm.movements.stored().len(), 1);
        let posted: FieldApplicationStockPosted = decode(farm.movements.events().last().unwrap());
        assert_eq!(posted.items[0].movement_id, exits[0].id());
        assert_eq!(posted.items[0].cost, 50_000);
    }

    #[tokio::test]
    async fn the_same_event_twice_is_a_duplicate() {
        let farm = farm();
        let first = request(&farm, vec![item(&farm.diesel, 10_000)]);
        let entry = first.inbox;
        post(&farm, first).await;
        let again = PostFieldApplicationStockRequest {
            inbox: entry,
            ..request(&farm, vec![item(&farm.diesel, 10_000)])
        };

        assert_eq!(post(&farm, again).await, Outcome::Duplicate);
        assert_eq!(farm.movements.stored().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_posts() {
        let farm = farm();
        let request = request(&farm, vec![item(&farm.diesel, 10)]);

        assert!(matches!(
            farm.usecase
                .handle(
                    &crate::application::usecases::fixtures::owner(farm.company_id),
                    request
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
