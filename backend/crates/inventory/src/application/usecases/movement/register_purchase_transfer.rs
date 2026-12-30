use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{EventEnvelope, InboxEntry, PurchaseRejected};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    HARVEST_NOT_FOUND, INSUFFICIENT_STOCK, INVALID, OWNER_NOT_FOUND, Outcome, PERIOD_CLOSED,
    PRODUCT_NOT_FOUND, movement_action, movement_registered, not_after_now, unavailable_code,
};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    AcceptedByFinance, MovementRecords, MovementRepository, NegativeBalance, Registration,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub struct RegisterPurchaseTransferRequest {
    pub purchase_id: Uuid,
    pub producer_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub occurred_at: DateTime<Utc>,
    pub inbox: InboxEntry,
}

pub struct RegisterPurchaseTransferResponse {
    pub data: Outcome,
}

pub struct RegisterPurchaseTransferUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
}

impl RegisterPurchaseTransferUseCase {
    pub fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
            harvest_repository,
            partner_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterPurchaseTransferRequest,
    ) -> Result<RegisterPurchaseTransferResponse, UseCaseError> {
        require_system(actor)?;
        let company_id = actor.company_id();
        let Some(taken) = request
            .quantity
            .checked_neg()
            .filter(|_| request.quantity > 0)
        else {
            return self.reject(actor, &request, INVALID).await;
        };

        let Some(product) = self
            .product_repository
            .find_by_id(company_id, request.product_id)
            .await?
        else {
            return self.reject(actor, &request, PRODUCT_NOT_FOUND).await;
        };
        if !self
            .partner_directory
            .exists(company_id, request.producer_id)
            .await?
        {
            return self.reject(actor, &request, OWNER_NOT_FOUND).await;
        }
        if let Some(harvest_id) = request.harvest_id {
            let crop = product.category().grain_crop();
            let found = self
                .harvest_repository
                .find_by_id(company_id, harvest_id)
                .await?
                .filter(|harvest| Some(harvest.crop()) == crop);
            if found.is_none() {
                return self.reject(actor, &request, HARVEST_NOT_FOUND).await;
            }
        }

        let (from_cost, to_cost) = if product.is_grain() {
            (LineCost::Known(0), LineCost::Known(0))
        } else {
            (LineCost::Average, LineCost::FromOrigin)
        };
        let Ok(movement) = Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Purchase(request.purchase_id),
            transfer_purpose: Some(TransferPurpose::Purchase),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: not_after_now(request.occurred_at),
            lines: vec![
                MovementLine::new(
                    company_id,
                    product.id(),
                    Some(request.producer_id),
                    request.harvest_id,
                    taken,
                    from_cost,
                ),
                MovementLine::new(
                    company_id,
                    product.id(),
                    None,
                    request.harvest_id,
                    request.quantity,
                    to_cost,
                ),
            ],
        }) else {
            return self.reject(actor, &request, INVALID).await;
        };

        let category = product.category().category();
        let records = |saved: &[Movement], negatives: &[NegativeBalance]| MovementRecords {
            actions: saved
                .iter()
                .map(|movement| {
                    movement_action(actor, "register_purchase_transfer", movement, negatives)
                })
                .collect(),
            events: saved
                .iter()
                .map(|movement| movement_registered(actor, movement, category, None))
                .collect(),
        };
        match self
            .movement_repository
            .register_accepted(
                AcceptedByFinance::Purchase,
                std::slice::from_ref(&movement),
                &request.inbox,
                &records,
            )
            .await?
        {
            Registration::Registered(saved, _) => Ok(RegisterPurchaseTransferResponse {
                data: Outcome::Registered(saved),
            }),
            Registration::Unavailable(entity) => {
                self.reject(actor, &request, unavailable_code(entity)).await
            }
            Registration::InsufficientStock(_) | Registration::NegativeUnconfirmed(_) => {
                self.reject(actor, &request, INSUFFICIENT_STOCK).await
            }
            Registration::Overflow(..) => self.reject(actor, &request, INVALID).await,
            Registration::PeriodClosed(_) => self.reject(actor, &request, PERIOD_CLOSED).await,
            Registration::AlreadyProcessed => Ok(RegisterPurchaseTransferResponse {
                data: Outcome::Duplicate,
            }),
        }
    }

    async fn reject(
        &self,
        actor: &Actor,
        request: &RegisterPurchaseTransferRequest,
        code: &'static str,
    ) -> Result<RegisterPurchaseTransferResponse, UseCaseError> {
        let event = EventEnvelope::new(
            actor,
            &PurchaseRejected {
                purchase_id: request.purchase_id,
                company_id: actor.company_id(),
                code: code.to_string(),
            },
        );
        let answered = self
            .movement_repository
            .answer(&request.inbox, &[event])
            .await?;
        Ok(RegisterPurchaseTransferResponse {
            data: if answered {
                Outcome::Rejected(code)
            } else {
                Outcome::Duplicate
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::MovementRegistered;

    use super::*;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{
        decode, inbox, member, soybean, soybean_harvest, system,
    };
    use crate::enterprise::entities::harvest::Harvest;
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::crop::Crop;

    struct Purchase {
        company_id: Uuid,
        soybean: Product,
        harvest: Harvest,
        corn: Harvest,
        producer: Uuid,
        movements: Arc<FakeMovementRepository>,
        usecase: RegisterPurchaseTransferUseCase,
    }

    fn purchase(producer_stock: i64) -> Purchase {
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let harvest = soybean_harvest(company_id);
        let corn = crate::application::usecases::fixtures::harvest(
            company_id,
            "Milho 2026",
            Crop::Corn,
            "2026-01-01",
            "2026-07-31",
        );
        let producer = Uuid::now_v7();
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_balance(
                    (company_id, soybean.id(), Some(producer), Some(harvest.id())),
                    producer_stock,
                    0,
                )
                .with_products(std::slice::from_ref(&soybean)),
        );
        let usecase = RegisterPurchaseTransferUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![soybean.clone()])),
            Arc::new(FakeHarvestRepository::with(vec![
                harvest.clone(),
                corn.clone(),
            ])),
            Arc::new(FakePartnerDirectory::default().with(company_id, producer, "João")),
        );
        Purchase {
            company_id,
            soybean,
            harvest,
            corn,
            producer,
            movements,
            usecase,
        }
    }

    fn request(purchase: &Purchase, quantity: i64) -> RegisterPurchaseTransferRequest {
        RegisterPurchaseTransferRequest {
            purchase_id: Uuid::now_v7(),
            producer_id: purchase.producer,
            product_id: purchase.soybean.id(),
            harvest_id: Some(purchase.harvest.id()),
            quantity,
            occurred_at: Utc::now(),
            inbox: inbox("inventory.PurchaseRegistered"),
        }
    }

    async fn register(purchase: &Purchase, request: RegisterPurchaseTransferRequest) -> Outcome {
        purchase
            .usecase
            .handle(&system(purchase.company_id), request)
            .await
            .unwrap()
            .data
    }

    #[tokio::test]
    async fn moves_the_bought_grain_from_the_producer_to_the_company_in_the_same_harvest() {
        let purchase = purchase(10_000);
        let request = request(&purchase, 8_000);
        let purchase_id = request.purchase_id;

        let outcome = register(&purchase, request).await;

        let Outcome::Registered(movements) = outcome else {
            panic!("expected a transfer")
        };
        assert_eq!(movements[0].origin(), MovementOrigin::Purchase(purchase_id));
        assert_eq!(
            movements[0].transfer_purpose(),
            Some(TransferPurpose::Purchase)
        );
        let key = |owner| {
            (
                purchase.company_id,
                purchase.soybean.id(),
                owner,
                Some(purchase.harvest.id()),
            )
        };
        assert_eq!(
            purchase.movements.balance(key(Some(purchase.producer))),
            (2_000, 0)
        );
        assert_eq!(purchase.movements.balance(key(None)), (8_000, 0));
        let event: MovementRegistered = decode(&purchase.movements.events()[0]);
        assert_eq!(event.purchase_id, Some(purchase_id));
        assert_eq!(event.transfer_purpose, Some(TransferPurpose::Purchase));
        assert_eq!(
            purchase.movements.actions()[0].action,
            "inventory.movement.register_purchase_transfer"
        );
    }

    #[tokio::test]
    async fn the_purchase_audit_record_has_the_reason_as_personal_data_and_the_producer_as_subject()
    {
        let purchase = purchase(10_000);

        register(&purchase, request(&purchase, 8_000)).await;

        let action = &purchase.movements.actions()[0];
        assert_eq!(action.personal_fields, ["/reason"]);
        assert!(action.after.as_ref().unwrap().pointer("/reason").is_some());
        assert_eq!(action.subject_ids, [purchase.producer]);
    }

    #[tokio::test]
    async fn a_purchase_beyond_the_producers_balance_leaves_him_negative() {
        let purchase = purchase(1_000);

        let outcome = register(&purchase, request(&purchase, 1_500)).await;

        assert!(matches!(outcome, Outcome::Registered(_)));
        let key = |owner| {
            (
                purchase.company_id,
                purchase.soybean.id(),
                owner,
                Some(purchase.harvest.id()),
            )
        };
        assert_eq!(
            purchase.movements.balance(key(Some(purchase.producer))),
            (-500, 0)
        );
        assert_eq!(purchase.movements.balance(key(None)), (1_500, 0));
        let after = purchase.movements.actions()[0].after.clone().unwrap();
        assert_eq!(after["negative_balances"][0]["quantity"], -500);
    }

    #[tokio::test]
    async fn a_purchase_from_an_already_negative_producer_takes_him_further_below_zero() {
        let purchase = purchase(-500);

        let outcome = register(&purchase, request(&purchase, 1_000)).await;

        assert!(matches!(outcome, Outcome::Registered(_)));
        let key = |owner| {
            (
                purchase.company_id,
                purchase.soybean.id(),
                owner,
                Some(purchase.harvest.id()),
            )
        };
        assert_eq!(
            purchase.movements.balance(key(Some(purchase.producer))),
            (-1_500, 0)
        );
        assert_eq!(purchase.movements.balance(key(None)), (1_000, 0));
        let after = purchase.movements.actions()[0].after.clone().unwrap();
        assert_eq!(after["negative_balances"][0]["quantity"], -1_500);
    }

    #[tokio::test]
    async fn checks_the_product_the_producer_and_the_harvest_in_this_order() {
        let purchase = purchase(1_000);
        let base = || request(&purchase, 500);
        let cases = [
            (
                RegisterPurchaseTransferRequest {
                    product_id: Uuid::now_v7(),
                    producer_id: Uuid::now_v7(),
                    ..base()
                },
                "product_not_found",
            ),
            (
                RegisterPurchaseTransferRequest {
                    producer_id: Uuid::now_v7(),
                    harvest_id: Some(Uuid::now_v7()),
                    ..base()
                },
                "owner_not_found",
            ),
            (
                RegisterPurchaseTransferRequest {
                    harvest_id: Some(purchase.corn.id()),
                    ..base()
                },
                "harvest_not_found",
            ),
        ];

        for (request, code) in cases {
            assert_eq!(register(&purchase, request).await, Outcome::Rejected(code));
            let rejected: PurchaseRejected = decode(purchase.movements.events().last().unwrap());
            assert_eq!(rejected.code, code);
        }
        assert!(purchase.movements.stored().is_empty());
        assert!(purchase.movements.actions().is_empty());
    }

    #[tokio::test]
    async fn the_same_event_twice_moves_the_grain_once() {
        let purchase = purchase(10_000);
        let first = request(&purchase, 1_000);
        let again = RegisterPurchaseTransferRequest {
            purchase_id: first.purchase_id,
            inbox: first.inbox,
            ..request(&purchase, 1_000)
        };

        register(&purchase, first).await;

        assert_eq!(register(&purchase, again).await, Outcome::Duplicate);
        assert_eq!(purchase.movements.stored().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_registers_a_purchase_transfer() {
        let purchase = purchase(10_000);

        assert!(matches!(
            purchase
                .usecase
                .handle(
                    &member(purchase.company_id, &["movement:create"]),
                    request(&purchase, 1)
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }

    #[tokio::test]
    async fn a_quantity_that_is_not_positive_is_rejected_as_invalid_and_recorded() {
        let purchase = purchase(10_000);

        for quantity in [0, -5, i64::MIN] {
            let request = request(&purchase, quantity);
            let entry = request.inbox;

            assert_eq!(
                register(&purchase, request).await,
                Outcome::Rejected("invalid")
            );
            let rejected: PurchaseRejected = decode(purchase.movements.events().last().unwrap());
            assert_eq!(rejected.code, "invalid");
            assert!(purchase.movements.recorded(&entry));
        }
        assert!(purchase.movements.stored().is_empty());
    }

    #[tokio::test]
    async fn a_transfer_that_would_overflow_the_company_stock_is_rejected_as_invalid_and_recorded()
    {
        let purchase = purchase(0);
        let key = |owner| {
            (
                purchase.company_id,
                purchase.soybean.id(),
                owner,
                Some(purchase.harvest.id()),
            )
        };
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_balance(key(Some(purchase.producer)), 10, 0)
                .with_balance(key(None), i64::MAX, 0)
                .with_products(std::slice::from_ref(&purchase.soybean)),
        );
        let usecase = RegisterPurchaseTransferUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![purchase.soybean.clone()])),
            Arc::new(FakeHarvestRepository::with(vec![purchase.harvest.clone()])),
            Arc::new(FakePartnerDirectory::default().with(
                purchase.company_id,
                purchase.producer,
                "João",
            )),
        );
        let request = request(&purchase, 10);
        let entry = request.inbox;

        let outcome = usecase
            .handle(&system(purchase.company_id), request)
            .await
            .unwrap()
            .data;

        assert_eq!(outcome, Outcome::Rejected("invalid"));
        let rejected: PurchaseRejected = decode(&movements.events()[0]);
        assert_eq!(rejected.code, "invalid");
        assert!(movements.recorded(&entry));
        assert!(movements.actions().is_empty());
        assert_eq!(movements.balance(key(Some(purchase.producer))), (10, 0));
    }

    fn with_stale_references(
        purchase: &Purchase,
        removed_product: bool,
        removed_harvest: bool,
    ) -> (Arc<FakeMovementRepository>, RegisterPurchaseTransferUseCase) {
        let mut product = purchase.soybean.clone();
        let mut harvest = purchase.harvest.clone();
        if removed_product {
            product.remove();
        }
        if removed_harvest {
            harvest.remove();
        }
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_balance(
                    (
                        purchase.company_id,
                        purchase.soybean.id(),
                        Some(purchase.producer),
                        Some(purchase.harvest.id()),
                    ),
                    10_000,
                    0,
                )
                .with_products(&[product])
                .with_harvests(&[harvest]),
        );
        let usecase = RegisterPurchaseTransferUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![purchase.soybean.clone()])),
            Arc::new(FakeHarvestRepository::with(vec![purchase.harvest.clone()])),
            Arc::new(FakePartnerDirectory::default().with(
                purchase.company_id,
                purchase.producer,
                "João",
            )),
        );
        (movements, usecase)
    }

    #[tokio::test]
    async fn a_product_or_harvest_removed_meanwhile_answers_its_code_and_moves_nothing() {
        let purchase = purchase(10_000);

        for (removed_product, removed_harvest, code) in [
            (true, false, "product_not_found"),
            (false, true, "harvest_not_found"),
        ] {
            let (movements, usecase) =
                with_stale_references(&purchase, removed_product, removed_harvest);
            let request = request(&purchase, 8_000);
            let (purchase_id, entry) = (request.purchase_id, request.inbox);

            let outcome = usecase
                .handle(&system(purchase.company_id), request)
                .await
                .unwrap()
                .data;

            assert_eq!(outcome, Outcome::Rejected(code));
            let events = movements.events();
            assert_eq!(events.len(), 1);
            let rejected: PurchaseRejected = decode(&events[0]);
            assert_eq!(rejected.code, code);
            assert_eq!(rejected.purchase_id, purchase_id);
            assert!(movements.recorded(&entry));
            assert!(movements.stored().is_empty());
            assert!(movements.actions().is_empty());
            assert_eq!(
                movements.balance((
                    purchase.company_id,
                    purchase.soybean.id(),
                    Some(purchase.producer),
                    Some(purchase.harvest.id())
                )),
                (10_000, 0)
            );
        }
    }

    #[tokio::test]
    async fn a_product_or_harvest_purged_meanwhile_answers_its_code_and_moves_nothing() {
        let purchase = purchase(10_000);

        for (purged, code) in [
            (purchase.soybean.id(), "product_not_found"),
            (purchase.harvest.id(), "harvest_not_found"),
        ] {
            let movements = Arc::new(
                FakeMovementRepository::default()
                    .with_balance(
                        (
                            purchase.company_id,
                            purchase.soybean.id(),
                            Some(purchase.producer),
                            Some(purchase.harvest.id()),
                        ),
                        10_000,
                        0,
                    )
                    .with_purged(&[purged]),
            );
            let usecase = RegisterPurchaseTransferUseCase::new(
                movements.clone(),
                Arc::new(FakeProductRepository::with(vec![purchase.soybean.clone()])),
                Arc::new(FakeHarvestRepository::with(vec![purchase.harvest.clone()])),
                Arc::new(FakePartnerDirectory::default().with(
                    purchase.company_id,
                    purchase.producer,
                    "João",
                )),
            );
            let request = request(&purchase, 8_000);
            let (purchase_id, entry) = (request.purchase_id, request.inbox);

            let outcome = usecase
                .handle(&system(purchase.company_id), request)
                .await
                .unwrap()
                .data;

            assert_eq!(outcome, Outcome::Rejected(code));
            let events = movements.events();
            assert_eq!(events.len(), 1);
            let rejected: PurchaseRejected = decode(&events[0]);
            assert_eq!(rejected.code, code);
            assert_eq!(rejected.purchase_id, purchase_id);
            assert!(movements.recorded(&entry));
            assert!(movements.stored().is_empty());
            assert!(movements.actions().is_empty());
        }
    }
}
