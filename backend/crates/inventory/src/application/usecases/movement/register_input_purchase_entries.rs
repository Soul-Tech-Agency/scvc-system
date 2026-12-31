use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{EventEnvelope, InboxEntry, InputReceiptRejected};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{
    INVALID, Outcome, PRODUCT_NOT_FOUND, insufficient_stock, movement_action, movement_registered,
    not_after_now, period_closed, unavailable_code,
};
use crate::application::repositories::traits::movement_repository::{
    AcceptedByFinance, MovementRecords, MovementRepository, NegativeBalance, Registration,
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
    /// The receipt that brought the items, when the purchase comes in parts.
    pub input_receipt_id: Option<Uuid>,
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

fn invalid_items() -> UseCaseError {
    DomainError::Invalid {
        field: "items",
        message: "Um item da compra de insumos tem quantidade ou custo inválido.".to_string(),
    }
    .into()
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

        if request
            .items
            .iter()
            .any(|item| item.quantity <= 0 || item.cost < 0)
        {
            return self.refuse(actor, &request, INVALID, invalid_items()).await;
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
            let Some(product) = products.get(&item.product_id) else {
                let missing = UseCaseError::NotFound("product");
                return self
                    .refuse(actor, &request, PRODUCT_NOT_FOUND, missing)
                    .await;
            };
            let cost = if product.is_grain() { 0 } else { item.cost };
            let entry = Movement::new(MovementDraft {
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
            });
            match entry {
                Ok(entry) => entries.push(entry.with_input_receipt(request.input_receipt_id)),
                Err(error) => {
                    return self.refuse(actor, &request, INVALID, error.into()).await;
                }
            }
            categories.push(product.category().category());
        }

        let records = |saved: &[Movement], negatives: &[NegativeBalance]| MovementRecords {
            actions: saved
                .iter()
                .map(|entry| {
                    movement_action(actor, "register_input_purchase_entries", entry, negatives)
                })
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
                .register_accepted(
                    AcceptedByFinance::InputPurchase,
                    &entries,
                    &request.inbox,
                    &records,
                )
                .await?
            {
                Registration::Registered(saved, _) => Outcome::Registered(saved),
                Registration::AlreadyProcessed => Outcome::Duplicate,
                Registration::InsufficientStock(_) | Registration::NegativeUnconfirmed(_) => {
                    return Err(insufficient_stock());
                }
                Registration::Overflow(..) => {
                    return self.refuse(actor, &request, INVALID, invalid_items()).await;
                }
                Registration::Unavailable(entity) => {
                    let missing = UseCaseError::NotFound(entity);
                    return self
                        .refuse(actor, &request, unavailable_code(entity), missing)
                        .await;
                }
                Registration::PeriodClosed(closed) => return Err(period_closed(closed, None)),
            },
        })
    }

    /// Goods that can never enter: the finance hears it of a receipt, and they are missing again.
    /// Of a purchase without one there is no answer, and the message fails with `error`.
    async fn refuse(
        &self,
        actor: &Actor,
        request: &RegisterInputPurchaseEntriesRequest,
        code: &'static str,
        error: UseCaseError,
    ) -> Result<RegisterInputPurchaseEntriesResponse, UseCaseError> {
        let Some(input_receipt_id) = request.input_receipt_id else {
            return Err(error);
        };
        let event = EventEnvelope::new(
            actor,
            &InputReceiptRejected {
                company_id: actor.company_id(),
                input_purchase_id: request.input_purchase_id,
                input_receipt_id,
                code: code.to_string(),
            },
        );
        let answered = self
            .movement_repository
            .answer(&request.inbox, &[event])
            .await?;
        Ok(RegisterInputPurchaseEntriesResponse {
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
    use crate::application::repositories::fakes::movement_repository::FakeMovementRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{decode, diesel, inbox, member, system, urea};

    fn request(items: Vec<InputPurchaseItemInput>) -> RegisterInputPurchaseEntriesRequest {
        RegisterInputPurchaseEntriesRequest {
            input_purchase_id: Uuid::now_v7(),
            input_receipt_id: None,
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
    async fn the_input_purchase_audit_records_have_the_reason_as_personal_data_and_no_subject() {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let movements = Arc::new(FakeMovementRepository::default());

        RegisterInputPurchaseEntriesUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![diesel.clone()])),
        )
        .handle(
            &system(company_id),
            request(vec![InputPurchaseItemInput {
                product_id: diesel.id(),
                quantity: 10,
                cost: 5,
            }]),
        )
        .await
        .unwrap();

        let action = &movements.actions()[0];
        assert_eq!(
            action.action,
            "inventory.movement.register_input_purchase_entries"
        );
        assert_eq!(action.personal_fields, ["/reason"]);
        assert!(action.after.as_ref().unwrap().pointer("/reason").is_some());
        assert!(action.subject_ids.is_empty());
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
            input_receipt_id: first.input_receipt_id,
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

    #[tokio::test]
    async fn an_item_with_a_quantity_not_positive_or_a_negative_cost_fails_with_a_fixed_error() {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let movements = Arc::new(FakeMovementRepository::default());
        let usecase = RegisterInputPurchaseEntriesUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![diesel.clone()])),
        );

        for (quantity, cost) in [(0, 5), (-1, 5), (i64::MIN, 0), (10, -1)] {
            let request = request(vec![
                InputPurchaseItemInput {
                    product_id: diesel.id(),
                    quantity: 10,
                    cost: 5,
                },
                InputPurchaseItemInput {
                    product_id: diesel.id(),
                    quantity,
                    cost,
                },
            ]);
            let entry = request.inbox;

            match usecase.handle(&system(company_id), request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                    assert_eq!(field, "items");
                    assert_eq!(
                        message,
                        "Um item da compra de insumos tem quantidade ou custo inválido."
                    );
                }
                other => panic!("expected a fixed invalid error, got {:?}", other.err()),
            }
            assert!(!movements.recorded(&entry));
        }
        assert!(movements.stored().is_empty());
    }

    #[tokio::test]
    async fn a_product_purged_while_the_entries_are_registered_fails_for_a_retry() {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let movements = Arc::new(FakeMovementRepository::default().with_purged(&[diesel.id()]));
        let request = request(vec![InputPurchaseItemInput {
            product_id: diesel.id(),
            quantity: 10,
            cost: 5,
        }]);
        let entry = request.inbox;

        let result = RegisterInputPurchaseEntriesUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![diesel.clone()])),
        )
        .handle(&system(company_id), request)
        .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("product"))));
        assert!(!movements.recorded(&entry));
        assert!(movements.stored().is_empty());
    }

    #[tokio::test]
    async fn items_that_would_overflow_the_balance_fail_with_the_fixed_error_and_register_nothing()
    {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let movements = Arc::new(FakeMovementRepository::default());
        let request = request(vec![
            InputPurchaseItemInput {
                product_id: diesel.id(),
                quantity: i64::MAX,
                cost: 5,
            },
            InputPurchaseItemInput {
                product_id: diesel.id(),
                quantity: 1,
                cost: 5,
            },
        ]);
        let entry = request.inbox;

        let result = RegisterInputPurchaseEntriesUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![diesel.clone()])),
        )
        .handle(&system(company_id), request)
        .await;

        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "items");
                assert_eq!(
                    message,
                    "Um item da compra de insumos tem quantidade ou custo inválido."
                );
            }
            other => panic!("expected the fixed invalid error, got {:?}", other.err()),
        }
        assert!(!movements.recorded(&entry));
        assert!(movements.stored().is_empty());
        assert_eq!(
            movements.balance((company_id, diesel.id(), None, None)),
            (0, 0)
        );
    }

    #[tokio::test]
    async fn a_receipt_that_can_never_enter_is_answered_once_and_nothing_of_it_enters() {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let of_diesel = |quantity| (diesel.id(), quantity, 5);
        let purged_before = Uuid::now_v7();
        let cases = [
            (
                vec![of_diesel(10), (purged_before, 10, 5)],
                None,
                PRODUCT_NOT_FOUND,
            ),
            (vec![of_diesel(10)], Some(diesel.id()), PRODUCT_NOT_FOUND),
            (vec![of_diesel(10), of_diesel(0)], None, INVALID),
            (vec![of_diesel(i64::MAX), of_diesel(1)], None, INVALID),
        ];

        for (items, purged_meanwhile, code) in cases {
            let movements = Arc::new(
                FakeMovementRepository::default().with_purged(purged_meanwhile.as_slice()),
            );
            let usecase = RegisterInputPurchaseEntriesUseCase::new(
                movements.clone(),
                Arc::new(FakeProductRepository::with(vec![diesel.clone()])),
            );
            let (purchase_id, receipt_id) = (Uuid::now_v7(), Uuid::now_v7());
            let entry = inbox("inventory.InputPurchaseRegistered");
            let delivered = || RegisterInputPurchaseEntriesRequest {
                input_purchase_id: purchase_id,
                input_receipt_id: Some(receipt_id),
                occurred_at: Utc::now(),
                items: items
                    .iter()
                    .map(|&(product_id, quantity, cost)| InputPurchaseItemInput {
                        product_id,
                        quantity,
                        cost,
                    })
                    .collect(),
                inbox: entry,
            };

            for outcome in [Outcome::Rejected(code), Outcome::Duplicate] {
                let handled = usecase
                    .handle(&system(company_id), delivered())
                    .await
                    .unwrap();
                assert_eq!(handled.data, outcome);
            }

            let answers: Vec<InputReceiptRejected> =
                movements.events().iter().map(decode).collect();
            assert_eq!(
                answers,
                [InputReceiptRejected {
                    company_id,
                    input_purchase_id: purchase_id,
                    input_receipt_id: receipt_id,
                    code: code.to_string(),
                }]
            );
            assert!(movements.stored().is_empty());
            assert!(movements.recorded(&entry));
        }
    }

    #[tokio::test]
    async fn each_entry_of_a_receipt_keeps_it_even_for_a_removed_product() {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let mut urea = urea(company_id);
        urea.remove();
        let movements = Arc::new(FakeMovementRepository::default());
        let receipt_id = Some(Uuid::now_v7());
        let item = |product_id| InputPurchaseItemInput {
            product_id,
            quantity: 10,
            cost: 5,
        };

        RegisterInputPurchaseEntriesUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![
                diesel.clone(),
                urea.clone(),
            ])),
        )
        .handle(
            &system(company_id),
            RegisterInputPurchaseEntriesRequest {
                input_receipt_id: receipt_id,
                ..request(vec![item(diesel.id()), item(urea.id())])
            },
        )
        .await
        .unwrap();

        let kept: Vec<Option<Uuid>> = movements
            .stored()
            .iter()
            .map(Movement::input_receipt_id)
            .collect();
        assert_eq!(kept, [receipt_id, receipt_id]);
        assert_eq!(
            movements.actions()[0].after.as_ref().unwrap()["input_receipt_id"],
            serde_json::json!(receipt_id)
        );
    }

    #[tokio::test]
    async fn an_entry_for_a_product_removed_meanwhile_is_still_registered() {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let mut removed = diesel.clone();
        removed.remove();
        let movements = Arc::new(FakeMovementRepository::default().with_products(&[removed]));
        let usecase = RegisterInputPurchaseEntriesUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![diesel.clone()])),
        );

        let outcome = usecase
            .handle(
                &system(company_id),
                request(vec![InputPurchaseItemInput {
                    product_id: diesel.id(),
                    quantity: 10,
                    cost: 5,
                }]),
            )
            .await
            .unwrap()
            .data;

        assert!(matches!(outcome, Outcome::Registered(entries) if entries.len() == 1));
        assert_eq!(
            movements.balance((company_id, diesel.id(), None, None)),
            (10, 5)
        );
    }

    #[tokio::test]
    async fn a_zero_cost_is_valid_and_an_empty_purchase_is_only_recorded() {
        let company_id = Uuid::now_v7();
        let diesel = diesel(company_id);
        let movements = Arc::new(FakeMovementRepository::default());
        let usecase = RegisterInputPurchaseEntriesUseCase::new(
            movements.clone(),
            Arc::new(FakeProductRepository::with(vec![diesel.clone()])),
        );

        let free = usecase
            .handle(
                &system(company_id),
                request(vec![InputPurchaseItemInput {
                    product_id: diesel.id(),
                    quantity: 10,
                    cost: 0,
                }]),
            )
            .await
            .unwrap()
            .data;
        let empty_request = request(Vec::new());
        let entry = empty_request.inbox;
        let empty = usecase
            .handle(&system(company_id), empty_request)
            .await
            .unwrap()
            .data;

        assert!(matches!(free, Outcome::Registered(entries) if entries.len() == 1));
        assert_eq!(empty, Outcome::Registered(Vec::new()));
        assert!(movements.recorded(&entry));
        assert_eq!(movements.stored().len(), 1);
    }
}
