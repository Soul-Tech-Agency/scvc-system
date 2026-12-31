use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{
    EventEnvelope, HarvestSurplusMovement, HarvestSurplusRecorded, HarvestSurplusRejected,
    InboxEntry,
};
use shared_kernel::text::harvest_text;
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    HARVEST_NOT_FOUND, INVALID, Outcome, PERIOD_CLOSED, PRODUCT_NOT_FOUND, insufficient_stock,
    movement_action, movement_registered, not_after_now, unavailable_code,
};
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    AcceptedByFinance, MovementRecords, MovementRepository, NegativeBalance, Registration,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub struct HarvestSurplusInput {
    pub product_id: Uuid,
    pub quantity: i64,
    pub ticket_ids: Vec<Uuid>,
}

pub struct RegisterHarvestSurplusRequest {
    pub closing_id: Uuid,
    pub harvest_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub surplus: Vec<HarvestSurplusInput>,
    pub inbox: InboxEntry,
}

pub struct RegisterHarvestSurplusResponse {
    pub data: Outcome,
}

pub struct RegisterHarvestSurplusUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
}

impl RegisterHarvestSurplusUseCase {
    pub fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
            harvest_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterHarvestSurplusRequest,
    ) -> Result<RegisterHarvestSurplusResponse, UseCaseError> {
        require_system(actor)?;
        let company_id = actor.company_id();
        let origin = MovementOrigin::HarvestClosing(request.closing_id);

        let existing = self
            .movement_repository
            .find_by_origin(company_id, origin)
            .await?;
        if !existing.is_empty() {
            let answer = recorded(actor, &request, &existing);
            return self
                .answer(&request, answer, Outcome::Registered(existing))
                .await;
        }

        if request.surplus.iter().any(|item| item.quantity < 0) {
            return self.reject(actor, &request, INVALID).await;
        }
        let items: Vec<&HarvestSurplusInput> = request
            .surplus
            .iter()
            .filter(|item| item.quantity > 0)
            .collect();
        let ids: Vec<Uuid> = items.iter().map(|item| item.product_id).collect();
        let found = self.product_repository.find_many(company_id, &ids).await?;
        let Some(products) = ids
            .iter()
            .map(|id| {
                found
                    .iter()
                    .find(|product| product.id() == *id && product.deleted_at().is_none())
                    .filter(|product| product.is_grain())
            })
            .collect::<Option<Vec<&Product>>>()
        else {
            return self.reject(actor, &request, PRODUCT_NOT_FOUND).await;
        };
        let Some(harvest) = self
            .harvest_repository
            .find_by_id(company_id, request.harvest_id)
            .await?
            .filter(|harvest| {
                products
                    .iter()
                    .all(|product| product.category().grain_crop() == Some(harvest.crop()))
            })
        else {
            return self.reject(actor, &request, HARVEST_NOT_FOUND).await;
        };

        if items.is_empty() {
            let answer = recorded(actor, &request, &[]);
            return self
                .answer(&request, answer, Outcome::Registered(Vec::new()))
                .await;
        }

        let occurred_at = not_after_now(request.occurred_at);
        let reason = format!(
            "Sobra técnica do fechamento da {}",
            harvest_text(harvest.name())
        );
        let mut adjustments = Vec::with_capacity(items.len());
        for (item, product) in items.iter().zip(&products) {
            let Ok(adjustment) = Movement::new(MovementDraft {
                company_id,
                kind: MovementKind::Adjustment,
                origin,
                transfer_purpose: None,
                reason: Some(reason.clone()),
                counterparty_id: None,
                used_in_harvest_id: None,
                occurred_at,
                lines: vec![MovementLine::new(
                    company_id,
                    product.id(),
                    None,
                    Some(harvest.id()),
                    item.quantity,
                    LineCost::Known(0),
                )],
            }) else {
                return self.reject(actor, &request, INVALID).await;
            };
            adjustments.push(adjustment);
        }

        let records = |saved: &[Movement], negatives: &[NegativeBalance]| MovementRecords {
            actions: saved
                .iter()
                .map(|movement| {
                    movement_action(actor, "register_harvest_surplus", movement, negatives)
                })
                .collect(),
            events: saved
                .iter()
                .zip(&products)
                .map(|(movement, product)| {
                    movement_registered(actor, movement, product.category().category(), None)
                })
                .chain([recorded(actor, &request, saved)])
                .collect(),
        };
        match self
            .movement_repository
            .register_accepted(
                AcceptedByFinance::HarvestClosing,
                &adjustments,
                &request.inbox,
                &records,
            )
            .await?
        {
            Registration::Registered(saved, _) => Ok(RegisterHarvestSurplusResponse {
                data: Outcome::Registered(saved),
            }),
            Registration::Unavailable(entity) => {
                self.reject(actor, &request, unavailable_code(entity)).await
            }
            Registration::Overflow(..) => self.reject(actor, &request, INVALID).await,
            Registration::PeriodClosed(_) => self.reject(actor, &request, PERIOD_CLOSED).await,
            Registration::InsufficientStock(_) | Registration::NegativeUnconfirmed(_) => {
                Err(insufficient_stock())
            }
            Registration::AlreadyProcessed => Ok(RegisterHarvestSurplusResponse {
                data: Outcome::Duplicate,
            }),
        }
    }

    async fn reject(
        &self,
        actor: &Actor,
        request: &RegisterHarvestSurplusRequest,
        code: &'static str,
    ) -> Result<RegisterHarvestSurplusResponse, UseCaseError> {
        let event = EventEnvelope::new(
            actor,
            &HarvestSurplusRejected {
                closing_id: request.closing_id,
                company_id: actor.company_id(),
                code: code.to_string(),
            },
        );
        self.answer(request, event, Outcome::Rejected(code)).await
    }

    async fn answer(
        &self,
        request: &RegisterHarvestSurplusRequest,
        event: EventEnvelope,
        outcome: Outcome,
    ) -> Result<RegisterHarvestSurplusResponse, UseCaseError> {
        let answered = self
            .movement_repository
            .answer(&request.inbox, &[event])
            .await?;
        Ok(RegisterHarvestSurplusResponse {
            data: if answered {
                outcome
            } else {
                Outcome::Duplicate
            },
        })
    }
}

fn recorded(
    actor: &Actor,
    request: &RegisterHarvestSurplusRequest,
    movements: &[Movement],
) -> EventEnvelope {
    EventEnvelope::new(
        actor,
        &HarvestSurplusRecorded {
            closing_id: request.closing_id,
            company_id: actor.company_id(),
            harvest_id: request.harvest_id,
            movements: movements
                .iter()
                .map(|movement| HarvestSurplusMovement {
                    product_id: movement.first_line().product_id(),
                    movement_id: movement.id(),
                })
                .collect(),
            ticket_ids: request
                .surplus
                .iter()
                .flat_map(|item| item.ticket_ids.iter().copied())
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
        decode, diesel, harvest, inbox, member, soybean, soybean_harvest, system,
    };
    use crate::enterprise::entities::harvest::Harvest;
    use crate::enterprise::value_objects::crop::Crop;
    use crate::enterprise::value_objects::product::category::ProductCategory;
    use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;

    struct Closing {
        company_id: Uuid,
        soybean: Product,
        organic: Product,
        harvest: Harvest,
        movements: Arc<FakeMovementRepository>,
        usecase: RegisterHarvestSurplusUseCase,
    }

    fn closing_with(
        movements: FakeMovementRepository,
        products: Vec<Product>,
        harvests: Vec<Harvest>,
    ) -> Closing {
        let company_id = products[0].company_id();
        let movements = Arc::new(movements);
        let usecase = RegisterHarvestSurplusUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(products.clone())),
            Arc::new(FakeHarvestRepository::with(harvests.clone())),
        );
        Closing {
            company_id,
            soybean: products[0].clone(),
            organic: products[1].clone(),
            harvest: harvests[0].clone(),
            movements,
            usecase,
        }
    }

    fn closing() -> Closing {
        let company_id = Uuid::now_v7();
        closing_with(
            FakeMovementRepository::default(),
            vec![soybean(company_id), organic(company_id)],
            vec![soybean_harvest(company_id)],
        )
    }

    fn organic(company_id: Uuid) -> Product {
        Product::new(
            company_id,
            "Soja orgânica",
            ProductCategory::Grain(Crop::Soybean),
            MeasurementUnit::Kilogram,
        )
        .unwrap()
    }

    fn item(product_id: Uuid, quantity: i64) -> HarvestSurplusInput {
        HarvestSurplusInput {
            product_id,
            quantity,
            ticket_ids: vec![Uuid::now_v7()],
        }
    }

    fn request(
        closing: &Closing,
        surplus: Vec<HarvestSurplusInput>,
    ) -> RegisterHarvestSurplusRequest {
        RegisterHarvestSurplusRequest {
            closing_id: Uuid::now_v7(),
            harvest_id: closing.harvest.id(),
            occurred_at: shared_kernel::now(),
            surplus,
            inbox: inbox("inventory.HarvestClosed"),
        }
    }

    async fn register(closing: &Closing, request: RegisterHarvestSurplusRequest) -> Outcome {
        closing
            .usecase
            .handle(&system(closing.company_id), request)
            .await
            .unwrap()
            .data
    }

    fn rejected_code(closing: &Closing) -> String {
        let events = closing.movements.events();
        assert_eq!(events.len(), 1);
        decode::<HarvestSurplusRejected>(&events[0]).code
    }

    #[tokio::test]
    async fn registers_one_adjustment_increase_per_product_in_the_company_stock_of_the_harvest() {
        let closing = closing();
        let request = request(
            &closing,
            vec![
                item(closing.soybean.id(), 3_000),
                item(closing.organic.id(), 0),
                item(closing.organic.id(), 1_500),
            ],
        );
        let closing_id = request.closing_id;
        let occurred_at = request.occurred_at;
        let ticket_ids: Vec<Uuid> = request
            .surplus
            .iter()
            .flat_map(|item| item.ticket_ids.clone())
            .collect();
        let entry = request.inbox;

        let Outcome::Registered(movements) = register(&closing, request).await else {
            panic!("expected adjustments")
        };

        assert_eq!(movements.len(), 2);
        for movement in &movements {
            assert_eq!(movement.kind(), MovementKind::Adjustment);
            assert_eq!(
                movement.origin(),
                MovementOrigin::HarvestClosing(closing_id)
            );
            assert_eq!(movement.occurred_at(), occurred_at);
            assert_eq!(
                movement.reason(),
                Some("Sobra técnica do fechamento da safra Soja 2025/26")
            );
            assert_eq!(movement.lines().len(), 1);
            assert_eq!(movement.first_line().owner_id(), None);
            assert_eq!(
                movement.first_line().harvest_id(),
                Some(closing.harvest.id())
            );
        }
        let key = |product: &Product| {
            (
                closing.company_id,
                product.id(),
                None,
                Some(closing.harvest.id()),
            )
        };
        assert_eq!(closing.movements.balance(key(&closing.soybean)), (3_000, 0));
        assert_eq!(closing.movements.balance(key(&closing.organic)), (1_500, 0));
        let events = closing.movements.events();
        assert_eq!(events.len(), 3);
        let first: MovementRegistered = decode(&events[0]);
        assert_eq!(first.movement_id, movements[0].id());
        assert_eq!(first.kind, MovementKind::Adjustment);
        assert_eq!(first.category, "grain");
        let answer: HarvestSurplusRecorded = decode(&events[2]);
        assert_eq!(answer.closing_id, closing_id);
        assert_eq!(answer.harvest_id, closing.harvest.id());
        assert_eq!(
            answer.movements,
            vec![
                HarvestSurplusMovement {
                    product_id: closing.soybean.id(),
                    movement_id: movements[0].id(),
                },
                HarvestSurplusMovement {
                    product_id: closing.organic.id(),
                    movement_id: movements[1].id(),
                },
            ]
        );
        assert_eq!(answer.ticket_ids, ticket_ids);
        let actions = closing.movements.actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(
            actions[0].action,
            "inventory.movement.register_harvest_surplus"
        );
        assert!(closing.movements.recorded(&entry));
    }

    #[tokio::test]
    async fn answers_with_the_existing_adjustments_when_the_closing_already_has_them() {
        let closing = closing();
        let first = request(&closing, vec![item(closing.soybean.id(), 3_000)]);
        let closing_id = first.closing_id;
        let Outcome::Registered(registered) = register(&closing, first).await else {
            panic!("expected adjustments")
        };
        let again = RegisterHarvestSurplusRequest {
            closing_id,
            ..request(&closing, vec![item(closing.soybean.id(), 9_000)])
        };
        let ticket_ids = again.surplus[0].ticket_ids.clone();

        let outcome = register(&closing, again).await;

        assert_eq!(outcome, Outcome::Registered(registered.clone()));
        assert_eq!(closing.movements.stored().len(), 1);
        assert_eq!(closing.movements.actions().len(), 1);
        let events = closing.movements.events();
        assert_eq!(events.len(), 3);
        let answer: HarvestSurplusRecorded = decode(&events[2]);
        assert_eq!(answer.movements[0].movement_id, registered[0].id());
        assert_eq!(answer.ticket_ids, ticket_ids);
        assert_eq!(
            closing.movements.balance((
                closing.company_id,
                closing.soybean.id(),
                None,
                Some(closing.harvest.id())
            )),
            (3_000, 0)
        );
    }

    #[tokio::test]
    async fn with_no_quantity_above_zero_registers_nothing_and_answers_recorded_without_movements()
    {
        let closing = closing();
        let request = request(&closing, vec![item(closing.soybean.id(), 0)]);
        let ticket_ids = request.surplus[0].ticket_ids.clone();
        let entry = request.inbox;

        let outcome = register(&closing, request).await;

        assert_eq!(outcome, Outcome::Registered(Vec::new()));
        assert!(closing.movements.stored().is_empty());
        assert!(closing.movements.actions().is_empty());
        let events = closing.movements.events();
        assert_eq!(events.len(), 1);
        let answer: HarvestSurplusRecorded = decode(&events[0]);
        assert!(answer.movements.is_empty());
        assert_eq!(answer.ticket_ids, ticket_ids);
        assert!(closing.movements.recorded(&entry));
    }

    #[tokio::test]
    async fn rejects_a_negative_quantity_as_invalid() {
        let closing = closing();
        let request = request(
            &closing,
            vec![
                item(closing.soybean.id(), 3_000),
                item(closing.organic.id(), -1),
            ],
        );
        let entry = request.inbox;

        let outcome = register(&closing, request).await;

        assert_eq!(outcome, Outcome::Rejected(INVALID));
        assert_eq!(rejected_code(&closing), INVALID);
        assert!(closing.movements.stored().is_empty());
        assert!(closing.movements.actions().is_empty());
        assert!(closing.movements.recorded(&entry));
    }

    #[tokio::test]
    async fn rejects_a_product_missing_removed_of_another_company_or_outside_grain() {
        let company_id = Uuid::now_v7();
        let mut removed = organic(company_id);
        removed.remove();
        let diesel = diesel(company_id);
        let foreign = soybean(Uuid::now_v7());

        for product_id in [Uuid::now_v7(), removed.id(), diesel.id(), foreign.id()] {
            let closing = closing_with(
                FakeMovementRepository::default(),
                vec![
                    soybean(company_id),
                    removed.clone(),
                    diesel.clone(),
                    foreign.clone(),
                ],
                vec![soybean_harvest(company_id)],
            );
            let request = request(&closing, vec![item(product_id, 10)]);

            let outcome = register(&closing, request).await;

            assert_eq!(outcome, Outcome::Rejected(PRODUCT_NOT_FOUND));
            assert_eq!(rejected_code(&closing), PRODUCT_NOT_FOUND);
            assert!(closing.movements.stored().is_empty());
        }
    }

    #[tokio::test]
    async fn rejects_a_harvest_missing_removed_of_another_company_or_of_another_crop() {
        let company_id = Uuid::now_v7();
        let mut removed = soybean_harvest(company_id);
        removed.remove();
        let corn = harvest(
            company_id,
            "Milho 2026",
            Crop::Corn,
            "2026-01-01",
            "2026-07-31",
        );
        let foreign = soybean_harvest(Uuid::now_v7());

        for harvest_id in [Uuid::now_v7(), removed.id(), corn.id(), foreign.id()] {
            let closing = closing_with(
                FakeMovementRepository::default(),
                vec![soybean(company_id), organic(company_id)],
                vec![removed.clone(), corn.clone(), foreign.clone()],
            );
            let request = RegisterHarvestSurplusRequest {
                harvest_id,
                ..request(&closing, vec![item(closing.soybean.id(), 10)])
            };

            let outcome = register(&closing, request).await;

            assert_eq!(outcome, Outcome::Rejected(HARVEST_NOT_FOUND));
            assert_eq!(rejected_code(&closing), HARVEST_NOT_FOUND);
            assert!(closing.movements.stored().is_empty());
        }
    }

    #[tokio::test]
    async fn a_harvest_removed_while_the_surplus_is_registered_is_not_found() {
        let company_id = Uuid::now_v7();
        let harvest = soybean_harvest(company_id);
        let mut removed = harvest.clone();
        removed.remove();
        let closing = closing_with(
            FakeMovementRepository::default().with_harvests(&[removed]),
            vec![soybean(company_id), organic(company_id)],
            vec![harvest],
        );
        let request = request(&closing, vec![item(closing.soybean.id(), 10)]);

        let outcome = register(&closing, request).await;

        assert_eq!(outcome, Outcome::Rejected(HARVEST_NOT_FOUND));
        assert!(closing.movements.stored().is_empty());
    }

    #[tokio::test]
    async fn a_balance_past_the_largest_bigint_is_rejected_as_invalid_writing_nothing() {
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let harvest = soybean_harvest(company_id);
        let closing = closing_with(
            FakeMovementRepository::default().with_balance(
                (company_id, soybean.id(), None, Some(harvest.id())),
                i64::MAX,
                0,
            ),
            vec![soybean.clone(), organic(company_id)],
            vec![harvest],
        );
        let request = request(&closing, vec![item(soybean.id(), 1)]);

        let outcome = register(&closing, request).await;

        assert_eq!(outcome, Outcome::Rejected(INVALID));
        assert_eq!(rejected_code(&closing), INVALID);
        assert!(closing.movements.stored().is_empty());
        assert!(closing.movements.actions().is_empty());
    }

    #[tokio::test]
    async fn a_redelivered_event_writes_nothing() {
        let closing = closing();
        let first = request(&closing, vec![item(closing.soybean.id(), 0)]);
        let again = RegisterHarvestSurplusRequest {
            closing_id: first.closing_id,
            inbox: first.inbox,
            ..request(&closing, vec![item(closing.soybean.id(), 0)])
        };
        register(&closing, first).await;

        let outcome = register(&closing, again).await;

        assert_eq!(outcome, Outcome::Duplicate);
        assert_eq!(closing.movements.events().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_registers_a_surplus() {
        let closing = closing();
        let request = request(&closing, vec![item(closing.soybean.id(), 10)]);

        let result = closing
            .usecase
            .handle(&member(closing.company_id, &["movement:create"]), request)
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
        assert!(closing.movements.events().is_empty());
    }
}
