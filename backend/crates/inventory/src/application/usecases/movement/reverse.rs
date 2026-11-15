use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{movement_action, movement_labels, movement_registered, registered};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::movement_repository::{
    MovementRecords, MovementRepository, NegativeBalance,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::{Labels, rule};
use crate::enterprise::entities::movement::Movement;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;

pub struct ReverseMovementRequest {
    pub id: Uuid,
}

pub struct ReverseMovementResponse {
    pub data: Movement,
    pub labels: Labels,
    pub negative_balances: Vec<NegativeBalance>,
    /// Same rule as `RegisterMovementResponse::shows_balances`.
    pub shows_balances: bool,
}

pub struct ReverseMovementUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
}

impl ReverseMovementUseCase {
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
        request: ReverseMovementRequest,
    ) -> Result<ReverseMovementResponse, UseCaseError> {
        actor.require("movement:create")?;
        let company_id = actor.company_id();

        let mut movement = self
            .movement_repository
            .find_by_id(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("movement"))?;
        if movement.company_id() != company_id || !movement.is_reversible() {
            return Err(rule(
                "movement_not_reversible",
                "Este movimento não pode ser estornado.",
            ));
        }

        let originals = match movement.origin() {
            MovementOrigin::InputPurchase(_) => self
                .movement_repository
                .find_by_origin(company_id, movement.origin())
                .await?
                .into_iter()
                .filter(|entry| {
                    entry.kind() == MovementKind::Entry && entry.reversed_by_id().is_none()
                })
                .collect(),
            _ => vec![movement.clone()],
        };
        let now = Utc::now();
        let reversals = originals
            .iter()
            .map(|original| Movement::reversal(original, now))
            .collect::<Result<Vec<_>, _>>()?;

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
        let categories = product_ids
            .iter()
            .map(|id| categories.get(id).copied())
            .collect::<Option<Vec<_>>>()
            .ok_or(UseCaseError::NotFound("product"))?;

        let records = |saved: &[Movement], negatives: &[NegativeBalance]| MovementRecords {
            actions: saved
                .iter()
                .map(|reversal| movement_action(actor, "reverse", reversal, negatives))
                .collect(),
            events: saved
                .iter()
                .zip(&originals)
                .zip(&categories)
                .map(|((reversal, original), category)| {
                    movement_registered(actor, reversal, category, Some(original))
                })
                .collect(),
        };
        let (saved, negative_balances) = registered(
            self.movement_repository
                .register(&reversals, None, &records)
                .await?,
        )?;
        if let Some(reversal) = saved
            .iter()
            .find(|reversal| reversal.origin() == MovementOrigin::Reversal(movement.id()))
        {
            movement.mark_reversed_by(reversal.id());
        }
        let labels = movement_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            self.partner_directory.as_ref(),
            company_id,
            std::slice::from_ref(&movement),
        )
        .await?;

        Ok(ReverseMovementResponse {
            data: movement,
            labels,
            negative_balances,
            shows_balances: actor.has("stock_balance:read"),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::events::MovementRegistered;
    use shared_kernel::value_objects::TransferPurpose;

    use super::*;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{decode, diesel, entry, member, soybean, urea};
    use crate::enterprise::entities::movement::{MovementDraft, MovementLine};
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::movement::line_cost::LineCost;

    fn usecase(
        movements: Arc<FakeMovementRepository>,
        products: Vec<Product>,
    ) -> ReverseMovementUseCase {
        ReverseMovementUseCase::new(
            movements,
            Arc::new(FakeProductRepository::with(products)),
            Arc::new(FakeHarvestRepository::default()),
            Arc::new(FakePartnerDirectory::default()),
        )
    }

    fn sale(product: &Product, buyer: Uuid, quantity: i64) -> Movement {
        let company_id = product.company_id();
        Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Manual,
            transfer_purpose: Some(TransferPurpose::Sale),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![
                MovementLine::new(
                    company_id,
                    product.id(),
                    None,
                    None,
                    -quantity,
                    LineCost::Known(0),
                ),
                MovementLine::new(
                    company_id,
                    product.id(),
                    Some(buyer),
                    None,
                    quantity,
                    LineCost::Known(0),
                ),
            ],
        })
        .unwrap()
    }

    fn input_entry(product: &Product, purchase_id: Uuid, quantity: i64, cost: i64) -> Movement {
        Movement::new(MovementDraft {
            origin: MovementOrigin::InputPurchase(purchase_id),
            ..draft_of(&entry(product, None, None, quantity, cost))
        })
        .unwrap()
    }

    fn draft_of(movement: &Movement) -> MovementDraft {
        MovementDraft {
            company_id: movement.company_id(),
            kind: movement.kind(),
            origin: movement.origin(),
            transfer_purpose: movement.transfer_purpose(),
            reason: movement.reason().map(str::to_string),
            counterparty_id: movement.counterparty_id(),
            used_in_harvest_id: movement.used_in_harvest_id(),
            occurred_at: movement.occurred_at(),
            lines: movement.lines().to_vec(),
        }
    }

    #[tokio::test]
    async fn reversing_a_purchase_that_crossed_zero_gives_back_the_whole_cost() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let joao = Uuid::now_v7();
        let purchase = Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Purchase(Uuid::now_v7()),
            transfer_purpose: Some(TransferPurpose::Purchase),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![
                MovementLine::new(
                    company_id,
                    product.id(),
                    Some(joao),
                    None,
                    -10_000,
                    LineCost::Known(-4_000),
                ),
                MovementLine::new(
                    company_id,
                    product.id(),
                    None,
                    None,
                    10_000,
                    LineCost::Known(4_000),
                ),
            ],
        })
        .unwrap();
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(purchase.clone())
                .with_balance((company_id, product.id(), Some(joao), None), -6_000, 0)
                .with_balance((company_id, product.id(), None, None), 10_000, 4_000),
        );

        usecase(movements.clone(), vec![product.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                ReverseMovementRequest { id: purchase.id() },
            )
            .await
            .unwrap();

        assert_eq!(
            movements.balance((company_id, product.id(), Some(joao), None)),
            (4_000, 4_000)
        );
        assert_eq!(
            movements.balance((company_id, product.id(), None, None)),
            (0, 0)
        );
    }

    #[tokio::test]
    async fn reverses_a_sale_and_marks_it_reversed() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let buyer = Uuid::now_v7();
        let sale = sale(&product, buyer, 600);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(sale.clone())
                .with_balance((company_id, product.id(), Some(buyer), None), 600, 0),
        );

        let reversed = usecase(movements.clone(), vec![product.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                ReverseMovementRequest { id: sale.id() },
            )
            .await
            .unwrap()
            .data;

        let reversal_id = reversed.reversed_by_id().unwrap();
        let reversal = movements
            .stored()
            .into_iter()
            .find(|movement| movement.id() == reversal_id)
            .unwrap();
        assert_eq!(reversal.kind(), MovementKind::Reversal);
        assert_eq!(reversal.origin(), MovementOrigin::Reversal(sale.id()));
        assert_eq!(reversal.lines()[0].quantity(), 600);
        assert_eq!(
            movements.balance((company_id, product.id(), None, None)),
            (600, 0)
        );
        assert_eq!(
            movements.balance((company_id, product.id(), Some(buyer), None)),
            (0, 0)
        );
        assert_eq!(movements.actions()[0].action, "inventory.movement.reverse");
        let event: MovementRegistered = decode(&movements.events()[0]);
        assert_eq!(event.reverses_id, Some(sale.id()));
        assert_eq!(event.kind, MovementKind::Reversal);
        assert_eq!(event.category, "grain");
    }

    #[tokio::test]
    async fn the_reversal_audit_record_has_the_reason_as_personal_data_and_the_buyer_as_subject() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let buyer = Uuid::now_v7();
        let sale = sale(&product, buyer, 600);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(sale.clone())
                .with_balance((company_id, product.id(), Some(buyer), None), 600, 0),
        );

        usecase(movements.clone(), vec![product.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                ReverseMovementRequest { id: sale.id() },
            )
            .await
            .unwrap();

        let action = &movements.actions()[0];
        assert_eq!(action.personal_fields, ["/reason"]);
        assert!(action.after.as_ref().unwrap().pointer("/reason").is_some());
        assert_eq!(action.subject_ids, [buyer]);
    }

    #[tokio::test]
    async fn a_product_purged_while_the_movement_is_reversed_is_not_found_and_writes_nothing() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let buyer = Uuid::now_v7();
        let sale = sale(&product, buyer, 600);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(sale.clone())
                .with_balance((company_id, product.id(), Some(buyer), None), 600, 0)
                .with_purged(&[product.id()]),
        );

        let result = usecase(movements.clone(), vec![product.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                ReverseMovementRequest { id: sale.id() },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("product"))));
        assert_eq!(movements.stored().len(), 1);
        assert!(movements.actions().is_empty());
    }

    #[tokio::test]
    async fn a_reversal_that_would_overflow_a_balance_is_invalid_on_that_line_and_writes_nothing() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let buyer = Uuid::now_v7();
        let sale = sale(&product, buyer, 600);
        let own = (company_id, product.id(), None, None);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(sale.clone())
                .with_balance(own, i64::MAX - 599, 0)
                .with_balance((company_id, product.id(), Some(buyer), None), 600, 0),
        );

        let result = usecase(movements.clone(), vec![product.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                ReverseMovementRequest { id: sale.id() },
            )
            .await;

        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                assert_eq!(field, "lines.0.quantity");
            }
            other => panic!("expected invalid, got {:?}", other.err()),
        }
        assert_eq!(movements.balance(own), (i64::MAX - 599, 0));
        assert_eq!(movements.stored().len(), 1);
        assert!(movements.actions().is_empty());
    }

    #[tokio::test]
    async fn reverses_every_entry_of_an_input_purchase_together_with_their_costs() {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let urea = urea(company_id);
        let purchase_id = Uuid::now_v7();
        let first = input_entry(&diesel, purchase_id, 1_000, 600);
        let second = input_entry(&urea, purchase_id, 5_000, 1_100);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(first.clone())
                .with_movement(second.clone())
                .with_balance((company_id, diesel.id(), None, None), 1_500, 900)
                .with_balance((company_id, urea.id(), None, None), 5_000, 1_100),
        );

        usecase(movements.clone(), vec![diesel.clone(), urea.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                ReverseMovementRequest { id: second.id() },
            )
            .await
            .unwrap();

        assert_eq!(
            movements.balance((company_id, diesel.id(), None, None)),
            (500, 300)
        );
        assert_eq!(
            movements.balance((company_id, urea.id(), None, None)),
            (0, 0)
        );
        let events: Vec<MovementRegistered> = movements.events().iter().map(decode).collect();
        assert_eq!(events.len(), 2);
        assert!(
            events
                .iter()
                .all(|event| event.input_purchase_id == Some(purchase_id))
        );
    }

    #[tokio::test]
    async fn reverses_nothing_when_the_stock_no_longer_has_one_of_the_entries() {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let urea = urea(company_id);
        let purchase_id = Uuid::now_v7();
        let first = input_entry(&diesel, purchase_id, 1_000, 600);
        let second = input_entry(&urea, purchase_id, 5_000, 1_100);
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(first.clone())
                .with_movement(second)
                .with_balance((company_id, diesel.id(), None, None), 1_000, 600)
                .with_balance((company_id, urea.id(), None, None), 4_000, 900),
        );

        assert!(matches!(
            usecase(movements.clone(), vec![diesel.clone(), urea])
                .handle(
                    &member(company_id, &["movement:create"]),
                    ReverseMovementRequest { id: first.id() }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "insufficient_stock",
                ..
            }))
        ));
        assert_eq!(
            movements.balance((company_id, diesel.id(), None, None)),
            (1_000, 600)
        );
        assert!(movements.events().is_empty());
    }

    #[tokio::test]
    async fn a_manual_entry_a_correction_or_a_reversed_movement_is_not_reversible() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let manual = entry(&product, None, None, 10, 0);
        let sale = sale(&product, Uuid::now_v7(), 10);
        let reversal = Movement::reversal(&sale, Utc::now()).unwrap();
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_movement(manual.clone())
                .with_movement(sale.clone())
                .with_movement(reversal.clone()),
        );
        let usecase = usecase(movements, vec![product]);

        for id in [manual.id(), sale.id(), reversal.id()] {
            assert!(matches!(
                usecase
                    .handle(
                        &member(company_id, &["movement:create"]),
                        ReverseMovementRequest { id }
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "movement_not_reversible",
                    ..
                }))
            ));
        }
    }

    #[tokio::test]
    async fn a_harvest_closing_adjustment_is_not_reversible() {
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        let surplus = Movement::new(MovementDraft {
            kind: MovementKind::Adjustment,
            origin: MovementOrigin::HarvestClosing(Uuid::now_v7()),
            reason: Some("Sobra técnica do fechamento da safra Soja 2025/26".to_string()),
            ..draft_of(&entry(&product, None, None, 10, 0))
        })
        .unwrap();
        let movements = Arc::new(FakeMovementRepository::default().with_movement(surplus.clone()));

        let result = usecase(movements.clone(), vec![product])
            .handle(
                &member(company_id, &["movement:create"]),
                ReverseMovementRequest { id: surplus.id() },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "movement_not_reversible",
                ..
            }))
        ));
        assert!(movements.events().is_empty());
    }

    #[tokio::test]
    async fn a_field_application_exit_is_undone_only_through_its_application() {
        let company_id = Uuid::now_v7();
        let product = diesel(company_id);
        let exit = Movement::new(MovementDraft {
            kind: MovementKind::Exit,
            origin: MovementOrigin::FieldApplication(Uuid::now_v7()),
            used_in_harvest_id: Some(Uuid::now_v7()),
            lines: vec![MovementLine::new(
                company_id,
                product.id(),
                None,
                None,
                -10,
                LineCost::Known(-5),
            )],
            ..draft_of(&entry(&product, None, None, 10, 0))
        })
        .unwrap();
        let movements = Arc::new(FakeMovementRepository::default().with_movement(exit.clone()));

        let result = usecase(movements.clone(), vec![product])
            .handle(
                &member(company_id, &["movement:create"]),
                ReverseMovementRequest { id: exit.id() },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "movement_not_reversible",
                ..
            }))
        ));
        assert!(movements.events().is_empty());
    }

    #[tokio::test]
    async fn a_movement_of_another_company_is_not_found() {
        let product = soybean(Uuid::now_v7());
        let sale = sale(&product, Uuid::now_v7(), 10);
        let movements = Arc::new(FakeMovementRepository::default().with_movement(sale.clone()));

        assert!(matches!(
            usecase(movements, vec![product])
                .handle(
                    &member(Uuid::now_v7(), &["movement:create"]),
                    ReverseMovementRequest { id: sale.id() }
                )
                .await,
            Err(UseCaseError::NotFound("movement"))
        ));
    }

    #[tokio::test]
    async fn requires_movement_create() {
        let company_id = Uuid::now_v7();

        assert!(matches!(
            usecase(Arc::new(FakeMovementRepository::default()), vec![])
                .handle(
                    &member(company_id, &["movement:read"]),
                    ReverseMovementRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("movement:create"))
        ));
    }

    #[tokio::test]
    async fn a_movement_of_a_product_removed_since_is_still_reversed() {
        let company_id = Uuid::now_v7();
        let mut removed = diesel(company_id);
        let purchase_id = Uuid::now_v7();
        let purchased = input_entry(&removed, purchase_id, 1_000, 600);
        removed.remove();
        let movements = Arc::new(
            FakeMovementRepository::default()
                .with_products(std::slice::from_ref(&removed))
                .with_movement(purchased.clone())
                .with_balance((company_id, removed.id(), None, None), 1_000, 600),
        );

        let reversed = usecase(movements.clone(), vec![removed.clone()])
            .handle(
                &member(company_id, &["movement:create"]),
                ReverseMovementRequest { id: purchased.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(reversed.reversed_by_id().is_some());
        assert_eq!(
            movements.balance((company_id, removed.id(), None, None)),
            (0, 0)
        );
        let event: MovementRegistered = decode(&movements.events()[0]);
        assert_eq!(event.category, "fuel");
    }
}
