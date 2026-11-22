use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, InboxEntry, InputPurchaseRegistered};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{not_after_now, registered, require_system, snapshot};
use crate::application::repositories::{
    MovementAction, MovementEvents, MovementRepository, Outcome, ProductRepository, Refusal,
    WriteExtra,
};
use crate::application::usecases::{MAX_AMOUNT, accepted};
use crate::enterprise::entities::{Movement, MovementDraft, MovementLine};
use crate::enterprise::value_objects::MovementOrigin;

pub(crate) struct RegisterInputPurchaseEntriesRequest {
    pub(crate) event: InputPurchaseRegistered,
    pub(crate) inbox: InboxEntry,
}

pub(crate) struct RegisterInputPurchaseEntriesResponse {
    pub(crate) data: Vec<Movement>,
}

pub(crate) struct RegisterInputPurchaseEntriesUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
}

impl RegisterInputPurchaseEntriesUseCase {
    pub(crate) fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterInputPurchaseEntriesRequest,
    ) -> Result<RegisterInputPurchaseEntriesResponse, UseCaseError> {
        require_system(actor)?;

        let event = request.event;
        let company_id = actor.company_id();
        if event
            .items
            .iter()
            .any(|item| item.quantity <= 0 || item.quantity > MAX_AMOUNT)
        {
            return Err(DomainError::invalid("quantity", "Quantidade inválida.").into());
        }
        if event
            .items
            .iter()
            .any(|item| item.cost < 0 || item.cost > MAX_AMOUNT)
        {
            return Err(DomainError::invalid("cost", "Custo inválido.").into());
        }
        let mut categories: HashMap<Uuid, &'static str> = HashMap::new();
        for item in &event.items {
            if categories.contains_key(&item.product_id) {
                continue;
            }
            let product = self
                .product_repository
                .find_including_removed(company_id, item.product_id)
                .await?
                .ok_or(UseCaseError::NotFound("product"))?;
            categories.insert(product.id(), product.category().as_str());
        }
        let now = Utc::now();
        let occurred_at = not_after_now(event.occurred_at, now);
        let entries = event
            .items
            .iter()
            .map(|item| {
                Movement::new(
                    MovementDraft {
                        company_id,
                        kind: MovementKind::Entry,
                        origin: MovementOrigin::InputPurchase(event.input_purchase_id),
                        transfer_purpose: None,
                        reason: None,
                        counterparty_id: None,
                        used_in_harvest_id: None,
                        occurred_at,
                        grain: categories.get(&item.product_id) == Some(&"grain"),
                        lines: vec![MovementLine::new(
                            1,
                            company_id,
                            item.product_id,
                            None,
                            None,
                            item.quantity,
                            item.cost,
                        )],
                    },
                    now,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        if entries.is_empty() {
            accepted(
                match self.movement_repository.answer(&[], &request.inbox).await? {
                    Outcome::Refused(Refusal::AlreadyProcessed) => Outcome::Done(()),
                    other => other,
                },
            )?;
            return Ok(RegisterInputPurchaseEntriesResponse { data: Vec::new() });
        }

        let owned_actor = actor.clone();
        let action: MovementAction = Box::new(move |saved: &[Movement]| {
            saved
                .iter()
                .map(|entry| {
                    ActionPerformed::new(
                        &owned_actor,
                        "inventory.movement.register_input_purchase_entries",
                        "movement",
                        entry.id(),
                    )
                    .after(snapshot(entry))
                })
                .collect()
        });
        let owned_actor = actor.clone();
        let events: MovementEvents = Box::new(move |saved: &[Movement]| {
            saved
                .iter()
                .map(|movement| {
                    let category = categories
                        .get(&movement.lines()[0].product_id)
                        .copied()
                        .unwrap_or_default();
                    registered(&owned_actor, movement, category, None)
                })
                .collect()
        });
        let outcome = self
            .movement_repository
            .register(
                entries,
                action,
                events,
                WriteExtra {
                    inbox: Some(request.inbox),
                    harvest_choice: None,
                },
            )
            .await?;
        let data = match outcome {
            Outcome::Refused(Refusal::AlreadyProcessed) => Vec::new(),
            other => accepted(other)?,
        };

        Ok(RegisterInputPurchaseEntriesResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use shared_kernel::events::{InputPurchaseItem, MovementRegistered};

    use super::*;
    use crate::application::usecases::movement::register::tests::Fixture;
    use crate::application::usecases::movement::reverse::{
        ReverseMovementRequest, ReverseMovementUseCase,
    };
    use crate::application::usecases::support::owner;
    use crate::enterprise::entities::product::tests::diesel;

    fn usecase(f: &Fixture) -> RegisterInputPurchaseEntriesUseCase {
        RegisterInputPurchaseEntriesUseCase::new(f.inventory.clone(), f.inventory.clone())
    }

    fn event(f: &Fixture, items: Vec<InputPurchaseItem>) -> InputPurchaseRegistered {
        InputPurchaseRegistered {
            input_purchase_id: Uuid::now_v7(),
            company_id: f.company_id,
            occurred_at: Utc.with_ymd_and_hms(2026, 1, 10, 3, 0, 0).unwrap(),
            items,
        }
    }

    #[tokio::test]
    async fn registers_one_entry_per_item_even_for_a_removed_product() {
        let f = Fixture::new();
        let mut removed = diesel(f.company_id);
        removed.remove(Utc::now());
        f.inventory.add_product(removed.clone());
        let purchase = event(
            &f,
            vec![
                InputPurchaseItem {
                    product_id: f.diesel.id(),
                    quantity: 2_000_000,
                    cost: 1_200_000,
                },
                InputPurchaseItem {
                    product_id: removed.id(),
                    quantity: 5,
                    cost: 50,
                },
            ],
        );
        let purchase_id = purchase.input_purchase_id;
        let inbox = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "inventory.InputPurchaseRegistered",
        };
        let actor = Actor::system(None, f.company_id);

        let entries = usecase(&f)
            .handle(
                &actor,
                RegisterInputPurchaseEntriesRequest {
                    event: purchase.clone(),
                    inbox: inbox.clone(),
                },
            )
            .await
            .unwrap()
            .data;
        let again = usecase(&f)
            .handle(
                &actor,
                RegisterInputPurchaseEntriesRequest {
                    event: purchase,
                    inbox,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(entries.len(), 2);
        assert!(again.is_empty());
        assert_eq!(f.inventory.movements().len(), 2);
        assert_eq!(
            f.inventory.balance(f.at(&f.diesel, None, None)).value,
            1_200_000
        );
        let registered = f.inventory.events()[0]
            .decode::<MovementRegistered>()
            .unwrap();
        assert_eq!(registered.input_purchase_id, Some(purchase_id));
        assert_eq!(registered.category, "fuel");
        let actions = f.inventory.actions();
        assert_eq!(actions.len(), 2);
        assert!(
            actions
                .iter()
                .all(|a| a.action == "inventory.movement.register_input_purchase_entries")
        );
        assert_eq!(
            actions.iter().map(|a| a.entity_id).collect::<Vec<_>>(),
            entries.iter().map(Movement::id).collect::<Vec<_>>()
        );
    }

    #[tokio::test]
    async fn reversing_one_entry_reverses_the_whole_purchase() {
        let f = Fixture::new();
        let entries = usecase(&f)
            .handle(
                &Actor::system(None, f.company_id),
                RegisterInputPurchaseEntriesRequest {
                    event: event(
                        &f,
                        vec![
                            InputPurchaseItem {
                                product_id: f.diesel.id(),
                                quantity: 10,
                                cost: 100,
                            },
                            InputPurchaseItem {
                                product_id: f.diesel.id(),
                                quantity: 5,
                                cost: 60,
                            },
                        ],
                    ),
                    inbox: InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "inventory.InputPurchaseRegistered",
                    },
                },
            )
            .await
            .unwrap()
            .data;

        ReverseMovementUseCase::new(
            f.inventory.clone(),
            f.inventory.clone(),
            f.directory.clone(),
        )
        .handle(
            &owner(f.company_id),
            ReverseMovementRequest {
                id: entries[0].id(),
            },
        )
        .await
        .unwrap();

        let balance = f.inventory.balance(f.at(&f.diesel, None, None));
        assert_eq!((balance.quantity, balance.value), (0, 0));
    }

    #[tokio::test]
    async fn rejects_invalid_amounts_and_unknown_products() {
        let f = Fixture::new();
        let request = |items| RegisterInputPurchaseEntriesRequest {
            event: event(&f, items),
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "inventory.InputPurchaseRegistered",
            },
        };
        let actor = Actor::system(None, f.company_id);

        let zero = usecase(&f)
            .handle(
                &actor,
                request(vec![InputPurchaseItem {
                    product_id: f.diesel.id(),
                    quantity: 0,
                    cost: 1,
                }]),
            )
            .await;
        let unknown = usecase(&f)
            .handle(
                &actor,
                request(vec![InputPurchaseItem {
                    product_id: Uuid::now_v7(),
                    quantity: 1,
                    cost: 1,
                }]),
            )
            .await;

        let costly = usecase(&f)
            .handle(
                &actor,
                request(vec![InputPurchaseItem {
                    product_id: f.diesel.id(),
                    quantity: 1,
                    cost: MAX_AMOUNT + 1,
                }]),
            )
            .await;

        assert!(matches!(
            costly,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "cost",
                ..
            }))
        ));
        assert!(f.inventory.state().inbox.is_empty());
        assert!(matches!(
            zero,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "quantity",
                ..
            }))
        ));
        assert!(matches!(unknown, Err(UseCaseError::NotFound("product"))));
        assert!(f.inventory.movements().is_empty());
    }
}
