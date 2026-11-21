use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, InboxEntry, TicketStockReversalRejected,
    TicketStockReversalRequested, TicketStockReversed,
};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{registered, require_system, snapshot, subject_ids};
use crate::application::repositories::{
    MovementAction, MovementEvents, MovementRepository, Outcome, ProductRepository, Refusal,
    WriteExtra,
};
use crate::application::usecases::accepted;
use crate::enterprise::entities::Movement;
use crate::enterprise::value_objects::MovementOrigin;

pub(crate) struct ReverseTicketStockRequest {
    pub(crate) event: TicketStockReversalRequested,
    pub(crate) inbox: InboxEntry,
}

pub(crate) struct ReverseTicketStockResponse {
    pub(crate) data: Option<Movement>,
}

pub(crate) struct ReverseTicketStockUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
}

impl ReverseTicketStockUseCase {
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
        request: ReverseTicketStockRequest,
    ) -> Result<ReverseTicketStockResponse, UseCaseError> {
        require_system(actor)?;

        let event = request.event;
        let inbox = request.inbox;
        let company_id = actor.company_id();
        if let Some(reversal_id) = self
            .movement_repository
            .find_reversal(company_id, event.movement_id)
            .await?
        {
            return self.reversed(actor, &event, reversal_id, inbox).await;
        }
        let Some(movement) = self
            .movement_repository
            .find_visible(company_id, event.movement_id)
            .await?
            .filter(|m| {
                m.company_id() == company_id
                    && matches!(m.kind(), MovementKind::Entry | MovementKind::Exit)
                    && m.origin() == MovementOrigin::Ticket(event.ticket_id)
            })
        else {
            return self
                .reject(actor, &event, "movement_not_found", inbox)
                .await;
        };
        let Some(product) = self
            .product_repository
            .find_by_id(company_id, movement.lines()[0].product_id)
            .await?
        else {
            return self.reject(actor, &event, "product_not_found", inbox).await;
        };

        let reversal = movement.reversal(Utc::now());
        let base = ActionPerformed::new(
            actor,
            "inventory.movement.reverse_ticket_stock",
            "movement",
            movement.id(),
        )
        .before(snapshot(&movement))
        .subject_ids(subject_ids(&movement));
        let action: MovementAction = Box::new(move |saved: &[Movement]| match saved.first() {
            Some(reversal) => base.after(snapshot(reversal)),
            None => base,
        });
        let owned_actor = actor.clone();
        let category = product.category().as_str();
        let ticket_id = event.ticket_id;
        let reversed = movement.clone();
        let events: MovementEvents = Box::new(move |saved: &[Movement]| {
            saved
                .first()
                .map(|reversal| {
                    vec![
                        registered(&owned_actor, reversal, category, Some(&reversed)),
                        EventEnvelope::new(
                            &owned_actor,
                            &TicketStockReversed {
                                ticket_id,
                                company_id,
                                movement_id: reversal.id(),
                            },
                        ),
                    ]
                })
                .unwrap_or_default()
        });
        let outcome = self
            .movement_repository
            .register(
                vec![reversal],
                action,
                events,
                WriteExtra {
                    inbox: Some(inbox.clone()),
                    harvest_choice: None,
                },
            )
            .await?;
        let code = match outcome {
            Outcome::Done(mut saved) => {
                return Ok(ReverseTicketStockResponse { data: saved.pop() });
            }
            Outcome::Refused(Refusal::AlreadyProcessed) => {
                return Ok(ReverseTicketStockResponse { data: None });
            }
            Outcome::Refused(Refusal::NotReversible) => {
                match self
                    .movement_repository
                    .find_reversal(company_id, event.movement_id)
                    .await?
                {
                    Some(reversal_id) => {
                        return self.reversed(actor, &event, reversal_id, inbox).await;
                    }
                    None => return accepted(Outcome::Refused(Refusal::NotReversible)),
                }
            }
            Outcome::Refused(Refusal::InsufficientStock) => "insufficient_stock",
            Outcome::Refused(Refusal::ProductNotFound) => "product_not_found",
            Outcome::Refused(other) => return accepted(Outcome::Refused(other)),
        };
        self.reject(actor, &event, code, inbox).await
    }

    async fn reversed(
        &self,
        actor: &Actor,
        event: &TicketStockReversalRequested,
        reversal_id: Uuid,
        inbox: InboxEntry,
    ) -> Result<ReverseTicketStockResponse, UseCaseError> {
        let answer = EventEnvelope::new(
            actor,
            &TicketStockReversed {
                ticket_id: event.ticket_id,
                company_id: actor.company_id(),
                movement_id: reversal_id,
            },
        );
        self.answer(answer, inbox).await
    }

    async fn reject(
        &self,
        actor: &Actor,
        event: &TicketStockReversalRequested,
        code: &str,
        inbox: InboxEntry,
    ) -> Result<ReverseTicketStockResponse, UseCaseError> {
        let answer = EventEnvelope::new(
            actor,
            &TicketStockReversalRejected {
                ticket_id: event.ticket_id,
                company_id: actor.company_id(),
                code: code.to_string(),
            },
        );
        self.answer(answer, inbox).await
    }

    async fn answer(
        &self,
        answer: EventEnvelope,
        inbox: InboxEntry,
    ) -> Result<ReverseTicketStockResponse, UseCaseError> {
        match self.movement_repository.answer(&[answer], &inbox).await? {
            Outcome::Done(()) | Outcome::Refused(Refusal::AlreadyProcessed) => {
                Ok(ReverseTicketStockResponse { data: None })
            }
            Outcome::Refused(other) => accepted(Outcome::Refused(other)),
        }
    }
}
