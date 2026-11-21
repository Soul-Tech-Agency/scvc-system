use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use serde_json::Value;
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

        let base = ActionPerformed::new(
            actor,
            "inventory.movement.register_input_purchase_entries",
            "input_purchase",
            event.input_purchase_id,
        );
        let action: MovementAction = Box::new(move |saved: &[Movement]| {
            base.after(Value::Array(saved.iter().map(snapshot).collect()))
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
