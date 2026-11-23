use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, InboxEntry, PurchaseRegistered, PurchaseRejected,
};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Actor, UseCaseError};

use super::{not_after_now, registered, require_system, snapshot, subject_ids};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::{
    HarvestRepository, MovementEvents, MovementRepository, Outcome, ProductRepository, Refusal,
    WriteExtra, single_action,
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
            return self.reject(actor, &event, "invalid_quantity", inbox).await;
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
        let action = single_action(move |saved: &[Movement]| match saved.first() {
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

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use shared_kernel::events::MovementRegistered;
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::movement::register::tests::Fixture;
    use crate::application::usecases::movement::reverse::{
        ReverseMovementRequest, ReverseMovementUseCase,
    };
    use crate::application::usecases::support::owner;

    fn purchase(f: &Fixture, quantity: i64) -> PurchaseRegistered {
        PurchaseRegistered {
            purchase_id: Uuid::now_v7(),
            company_id: f.company_id,
            producer_id: f.partner,
            product_id: f.soybean.id(),
            harvest_id: Some(f.harvest.id()),
            quantity,
            occurred_at: Utc.with_ymd_and_hms(2026, 1, 10, 3, 0, 0).unwrap(),
        }
    }

    async fn register(f: &Fixture, event: PurchaseRegistered) -> Option<Movement> {
        RegisterPurchaseTransferUseCase::new(
            f.inventory.clone(),
            f.inventory.clone(),
            f.inventory.clone(),
            f.directory.clone(),
        )
        .handle(
            &Actor::system(None, f.company_id),
            RegisterPurchaseTransferRequest {
                event,
                inbox: InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "inventory.PurchaseRegistered",
                },
            },
        )
        .await
        .unwrap()
        .data
    }

    fn rejection(f: &Fixture) -> Option<String> {
        f.inventory
            .events()
            .iter()
            .rev()
            .find_map(|e| {
                e.decode::<PurchaseRejected>()
                    .ok()
                    .filter(|_| e.event_type == "PurchaseRejected")
            })
            .map(|r| r.code)
    }

    #[tokio::test]
    async fn moves_the_purchased_grain_to_own_stock_in_the_same_harvest() {
        let f = Fixture::new();
        let held = f.at(&f.soybean, Some(f.partner), Some(f.harvest.id()));
        f.inventory.set_balance(held, 60_000_000, 0);
        let event = purchase(&f, 60_000_000);
        let purchase_id = event.purchase_id;

        let transfer = register(&f, event).await.unwrap();

        assert_eq!(transfer.transfer_purpose(), Some(TransferPurpose::Purchase));
        assert_eq!(transfer.origin(), MovementOrigin::Purchase(purchase_id));
        assert_eq!(f.inventory.balance(held).quantity, 0);
        assert_eq!(
            f.inventory
                .balance(f.at(&f.soybean, None, Some(f.harvest.id())))
                .quantity,
            60_000_000
        );
        let registered = f.inventory.events()[0]
            .decode::<MovementRegistered>()
            .unwrap();
        assert_eq!(registered.purchase_id, Some(purchase_id));
    }

    #[tokio::test]
    async fn rejects_in_the_documented_order() {
        let f = Fixture::new();
        let mut unknown_product = purchase(&f, 1);
        unknown_product.product_id = Uuid::now_v7();
        let mut unknown_producer = purchase(&f, 1);
        unknown_producer.producer_id = Uuid::now_v7();
        let mut unknown_harvest = purchase(&f, 1);
        unknown_harvest.harvest_id = Some(Uuid::now_v7());

        for (event, code) in [
            (purchase(&f, 0), "invalid_quantity"),
            (purchase(&f, MAX_AMOUNT + 1), "invalid_quantity"),
            (unknown_product, "product_not_found"),
            (unknown_producer, "owner_not_found"),
            (unknown_harvest, "harvest_not_found"),
            (purchase(&f, 1), "insufficient_stock"),
        ] {
            assert!(register(&f, event).await.is_none());
            assert_eq!(rejection(&f).as_deref(), Some(code));
        }
        assert!(f.inventory.movements().is_empty());
    }

    #[tokio::test]
    async fn a_purchase_beyond_a_short_or_negative_balance_is_rejected() {
        let f = Fixture::new();
        let held = f.at(&f.soybean, Some(f.partner), Some(f.harvest.id()));

        for quantity in [100, -100] {
            f.inventory.set_balance(held, quantity, 0);

            assert!(register(&f, purchase(&f, 200)).await.is_none());
            assert_eq!(rejection(&f).as_deref(), Some("insufficient_stock"));
            assert_eq!(f.inventory.balance(held).quantity, quantity);
        }
        assert!(f.inventory.movements().is_empty());
        assert!(f.inventory.actions().is_empty());
    }

    #[tokio::test]
    async fn reversing_a_purchase_whose_grain_was_sold_takes_own_stock_negative() {
        let f = Fixture::new();
        let held = f.at(&f.soybean, Some(f.partner), Some(f.harvest.id()));
        let own = f.at(&f.soybean, None, Some(f.harvest.id()));
        f.inventory.set_balance(held, 1_000, 0);
        let transfer = register(&f, purchase(&f, 1_000)).await.unwrap();
        f.inventory.set_balance(own, 300, 0);

        let reversal = ReverseMovementUseCase::new(
            f.inventory.clone(),
            f.inventory.clone(),
            f.directory.clone(),
        )
        .handle(
            &owner(f.company_id),
            ReverseMovementRequest { id: transfer.id() },
        )
        .await
        .unwrap()
        .data;

        assert_eq!(reversal.origin(), MovementOrigin::Reversal(transfer.id()));
        assert_eq!(f.inventory.balance(own).quantity, -700);
        assert_eq!(f.inventory.balance(held).quantity, 1_000);
    }

    #[tokio::test]
    async fn a_purchase_transfer_is_reversed_through_reverse_movement() {
        let f = Fixture::new();
        let held = f.at(&f.soybean, Some(f.partner), Some(f.harvest.id()));
        f.inventory.set_balance(held, 1_000, 0);
        let transfer = register(&f, purchase(&f, 1_000)).await.unwrap();

        ReverseMovementUseCase::new(
            f.inventory.clone(),
            f.inventory.clone(),
            f.directory.clone(),
        )
        .handle(
            &owner(f.company_id),
            ReverseMovementRequest { id: transfer.id() },
        )
        .await
        .unwrap();

        assert_eq!(f.inventory.balance(held).quantity, 1_000);
    }
}
