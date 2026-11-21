use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, InboxEntry, TicketStockPosted, TicketStockRejected,
    TicketStockRequested,
};
use shared_kernel::value_objects::{MovementKind, TicketStockKind};
use shared_kernel::{Actor, DomainError, UseCaseError};

use super::{brasilia_date, not_after_now, registered, require_system, snapshot, subject_ids};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::{
    HarvestChoice, HarvestRepository, MovementAction, MovementEvents, MovementRepository, Outcome,
    ProductRepository, Refusal, WriteExtra,
};
use crate::application::usecases::{MAX_AMOUNT, accepted};
use crate::enterprise::entities::{Movement, MovementDraft, MovementLine};
use crate::enterprise::value_objects::{MeasurementUnit, MovementOrigin};

pub(crate) struct PostTicketStockRequest {
    pub(crate) event: TicketStockRequested,
    pub(crate) inbox: InboxEntry,
}

pub(crate) struct PostTicketStockResponse {
    pub(crate) data: Option<Movement>,
}

pub(crate) struct PostTicketStockUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partners: Arc<dyn PartnerDirectory>,
}

impl PostTicketStockUseCase {
    pub(crate) fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        partners: Arc<dyn PartnerDirectory>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
            harvest_repository,
            partners,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: PostTicketStockRequest,
    ) -> Result<PostTicketStockResponse, UseCaseError> {
        require_system(actor)?;

        let event = request.event;
        let inbox = request.inbox;
        let company_id = actor.company_id();
        if event.quantity_grams <= 0 || event.quantity_grams > MAX_AMOUNT {
            return Err(DomainError::invalid("quantity_grams", "Quantidade inválida.").into());
        }
        let Some(product) = self
            .product_repository
            .find_by_id(company_id, event.product_id)
            .await?
        else {
            return self.reject(actor, &event, "product_not_found", inbox).await;
        };
        if product.unit() != MeasurementUnit::Kilogram {
            return self
                .reject(actor, &event, "product_unit_not_kilogram", inbox)
                .await;
        }
        if let Some(owner_id) = event.owner_id
            && !self.partners.exists(company_id, owner_id).await?
        {
            return self.reject(actor, &event, "owner_not_found", inbox).await;
        }
        let now = Utc::now();
        let occurred_at = not_after_now(event.occurred_at, now);
        let date = brasilia_date(occurred_at);
        let crop = product.category().grain_crop();
        let harvest_id = match (crop, event.harvest_id) {
            (Some(crop), Some(id)) => {
                match self.harvest_repository.find_by_id(company_id, id).await? {
                    Some(harvest) if harvest.crop() == crop => Some(id),
                    _ => return self.reject(actor, &event, "harvest_not_found", inbox).await,
                }
            }
            (Some(crop), None) if event.kind == TicketStockKind::Entry => self
                .harvest_repository
                .find_containing(company_id, crop, date)
                .await?
                .map(|harvest| harvest.id()),
            _ => None,
        };
        let (kind, sign) = match event.kind {
            TicketStockKind::Entry => (MovementKind::Entry, 1),
            TicketStockKind::Exit => (MovementKind::Exit, -1),
        };
        let movement = Movement::new(
            MovementDraft {
                company_id,
                kind,
                origin: MovementOrigin::Ticket(event.ticket_id),
                transfer_purpose: None,
                reason: None,
                counterparty_id: (kind == MovementKind::Exit)
                    .then_some(event.counterparty_id)
                    .flatten(),
                used_in_harvest_id: None,
                occurred_at,
                grain: crop.is_some(),
                lines: vec![MovementLine::new(
                    1,
                    company_id,
                    product.id(),
                    event.owner_id,
                    harvest_id,
                    sign * event.quantity_grams,
                    0,
                )],
            },
            now,
        )?;
        let harvest_choice = match (crop, harvest_id, kind) {
            (Some(crop), None, MovementKind::Exit) => Some(HarvestChoice { crop, date }),
            _ => None,
        };

        let base = ActionPerformed::new(
            actor,
            "inventory.movement.post_ticket_stock",
            "movement",
            movement.id(),
        )
        .subject_ids(subject_ids(&movement));
        let action: MovementAction = Box::new(move |saved: &[Movement]| match saved.first() {
            Some(movement) => base
                .after(snapshot(movement))
                .subject_ids(subject_ids(movement)),
            None => base,
        });
        let owned_actor = actor.clone();
        let category = product.category().as_str();
        let ticket_id = event.ticket_id;
        let events: MovementEvents = Box::new(move |saved: &[Movement]| {
            saved
                .first()
                .map(|movement| {
                    vec![
                        registered(&owned_actor, movement, category, None),
                        EventEnvelope::new(
                            &owned_actor,
                            &TicketStockPosted {
                                ticket_id,
                                company_id,
                                movement_id: movement.id(),
                            },
                        ),
                    ]
                })
                .unwrap_or_default()
        });
        let outcome = self
            .movement_repository
            .register(
                vec![movement],
                action,
                events,
                WriteExtra {
                    inbox: Some(inbox.clone()),
                    harvest_choice,
                },
            )
            .await?;
        let code = match outcome {
            Outcome::Done(mut saved) => {
                return Ok(PostTicketStockResponse { data: saved.pop() });
            }
            Outcome::Refused(Refusal::AlreadyProcessed) => {
                return Ok(PostTicketStockResponse { data: None });
            }
            Outcome::Refused(Refusal::InsufficientStock) => "insufficient_stock",
            Outcome::Refused(Refusal::ProductNotFound) => "product_not_found",
            Outcome::Refused(Refusal::HarvestNotFound) => "harvest_not_found",
            Outcome::Refused(other) => return accepted(Outcome::Refused(other)),
        };
        self.reject(actor, &event, code, inbox).await
    }

    async fn reject(
        &self,
        actor: &Actor,
        event: &TicketStockRequested,
        code: &str,
        inbox: InboxEntry,
    ) -> Result<PostTicketStockResponse, UseCaseError> {
        let answer = EventEnvelope::new(
            actor,
            &TicketStockRejected {
                ticket_id: event.ticket_id,
                company_id: actor.company_id(),
                code: code.to_string(),
            },
        );
        match self.movement_repository.answer(&[answer], &inbox).await? {
            Outcome::Done(()) | Outcome::Refused(Refusal::AlreadyProcessed) => {
                Ok(PostTicketStockResponse { data: None })
            }
            Outcome::Refused(other) => accepted(Outcome::Refused(other)),
        }
    }
}
