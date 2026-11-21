use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, InboxEntry, PurchaseRegistered, PurchaseRejected,
};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Actor, DomainError, UseCaseError};

use super::{not_after_now, registered, require_system, snapshot, subject_ids};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::{
    HarvestRepository, MovementAction, MovementEvents, MovementRepository, Outcome,
    ProductRepository, Refusal, WriteExtra,
};
use crate::application::usecases::{MAX_AMOUNT, accepted};
use crate::enterprise::entities::{Movement, MovementDraft, MovementLine};
use crate::enterprise::value_objects::MovementOrigin;

pub(crate) struct RegisterPurchaseTransferRequest {
    pub(crate) event: PurchaseRegistered,
    pub(crate) inbox: InboxEntry,
}

pub(crate) struct RegisterPurchaseTransferResponse {
    pub(crate) data: Option<Movement>,
}

pub(crate) struct RegisterPurchaseTransferUseCase {
    movement_repository: Arc<dyn MovementRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    partners: Arc<dyn PartnerDirectory>,
}

impl RegisterPurchaseTransferUseCase {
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
        request: RegisterPurchaseTransferRequest,
    ) -> Result<RegisterPurchaseTransferResponse, UseCaseError> {
        require_system(actor)?;

        let event = request.event;
        let inbox = request.inbox;
        let company_id = actor.company_id();
        if event.quantity <= 0 || event.quantity > MAX_AMOUNT {
            return Err(DomainError::invalid("quantity", "Quantidade inválida.").into());
        }
        let Some(product) = self
            .product_repository
            .find_by_id(company_id, event.product_id)
            .await?
        else {
            return self.reject(actor, &event, "product_not_found", inbox).await;
        };
        if !self.partners.exists(company_id, event.producer_id).await? {
            return self.reject(actor, &event, "owner_not_found", inbox).await;
        }
        if let Some(harvest_id) = event.harvest_id {
            let crop = product.category().grain_crop();
            let valid = match self
                .harvest_repository
                .find_by_id(company_id, harvest_id)
                .await?
            {
                Some(harvest) => Some(harvest.crop()) == crop,
                None => false,
            };
            if !valid {
                return self.reject(actor, &event, "harvest_not_found", inbox).await;
            }
        }
        let now = Utc::now();
        let movement = Movement::new(
            MovementDraft {
                company_id,
                kind: MovementKind::Transfer,
                origin: MovementOrigin::Purchase(event.purchase_id),
                transfer_purpose: Some(TransferPurpose::Purchase),
                reason: None,
                counterparty_id: None,
                used_in_harvest_id: None,
                occurred_at: not_after_now(event.occurred_at, now),
                grain: product.category().is_grain(),
                lines: vec![
                    MovementLine::new(
                        1,
                        company_id,
                        product.id(),
                        Some(event.producer_id),
                        event.harvest_id,
                        -event.quantity,
                        0,
                    ),
                    MovementLine::new(
                        2,
                        company_id,
                        product.id(),
                        None,
                        event.harvest_id,
                        event.quantity,
                        0,
                    ),
                ],
            },
            now,
        )?;

        let base = ActionPerformed::new(
            actor,
            "inventory.movement.register_purchase_transfer",
            "movement",
            movement.id(),
        )
        .subject_ids(subject_ids(&movement));
        let action: MovementAction = Box::new(move |saved: &[Movement]| match saved.first() {
            Some(movement) => base.after(snapshot(movement)),
            None => base,
        });
        let owned_actor = actor.clone();
        let category = product.category().as_str();
        let events: MovementEvents = Box::new(move |saved: &[Movement]| {
            saved
                .iter()
                .map(|movement| registered(&owned_actor, movement, category, None))
                .collect()
        });
        let outcome = self
            .movement_repository
            .register(
                vec![movement],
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
                return Ok(RegisterPurchaseTransferResponse { data: saved.pop() });
            }
            Outcome::Refused(Refusal::AlreadyProcessed) => {
                return Ok(RegisterPurchaseTransferResponse { data: None });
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
        event: &PurchaseRegistered,
        code: &str,
        inbox: InboxEntry,
    ) -> Result<RegisterPurchaseTransferResponse, UseCaseError> {
        let answer = EventEnvelope::new(
            actor,
            &PurchaseRejected {
                purchase_id: event.purchase_id,
                company_id: actor.company_id(),
                code: code.to_string(),
            },
        );
        match self.movement_repository.answer(&[answer], &inbox).await? {
            Outcome::Done(()) | Outcome::Refused(Refusal::AlreadyProcessed) => {
                Ok(RegisterPurchaseTransferResponse { data: None })
            }
            Outcome::Refused(other) => accepted(Outcome::Refused(other)),
        }
    }
}
