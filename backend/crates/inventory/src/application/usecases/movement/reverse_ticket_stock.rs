use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, InboxEntry, TicketStockReversalRejected,
    TicketStockReversalRequested, TicketStockReversed,
};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::partner_directory::PartnerDirectory;

use super::{registered, require_system, snapshot, subject_ids};
use crate::application::repositories::{
    MovementEvents, MovementRepository, Outcome, ProductRepository, Refusal, WriteExtra,
    single_action,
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
    partners: Arc<dyn PartnerDirectory>,
}

impl ReverseTicketStockUseCase {
    pub(crate) fn new(
        movement_repository: Arc<dyn MovementRepository>,
        product_repository: Arc<dyn ProductRepository>,
        partners: Arc<dyn PartnerDirectory>,
    ) -> Self {
        Self {
            movement_repository,
            product_repository,
            partners,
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
        for owner_id in movement.lines().iter().filter_map(|l| l.owner_id) {
            if !self
                .partners
                .exists_including_removed(company_id, owner_id)
                .await?
            {
                return self.reject(actor, &event, "owner_not_found", inbox).await;
            }
        }

        let reversal = movement.reversal(Utc::now());
        let base = ActionPerformed::new(
            actor,
            "inventory.movement.reverse_ticket_stock",
            "movement",
            movement.id(),
        )
        .before(snapshot(&movement))
        .subject_ids(subject_ids(&movement));
        let action = single_action(move |saved: &[Movement]| match saved.first() {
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

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use shared_kernel::events::{MovementRegistered, TicketStockRequested};
    use shared_kernel::value_objects::TicketStockKind;

    use super::*;
    use crate::application::usecases::movement::post_ticket_stock::{
        PostTicketStockRequest, PostTicketStockUseCase,
    };
    use crate::application::usecases::movement::register::tests::Fixture;
    use crate::enterprise::entities::product::tests::soybean_seed;

    fn inbox() -> InboxEntry {
        InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "inventory.TicketStockReversalRequested",
        }
    }

    async fn posted(f: &Fixture, kind: TicketStockKind, quantity: i64) -> (Uuid, Movement) {
        let ticket_id = Uuid::now_v7();
        let movement = PostTicketStockUseCase::new(
            f.inventory.clone(),
            f.inventory.clone(),
            f.inventory.clone(),
            f.directory.clone(),
        )
        .handle(
            &Actor::system(None, f.company_id),
            PostTicketStockRequest {
                event: TicketStockRequested {
                    ticket_id,
                    company_id: f.company_id,
                    kind,
                    product_id: f.soybean.id(),
                    owner_id: Some(f.partner),
                    counterparty_id: None,
                    harvest_id: None,
                    quantity_grams: quantity,
                    occurred_at: Utc.with_ymd_and_hms(2026, 1, 10, 15, 0, 0).unwrap(),
                },
                inbox: InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "inventory.TicketStockRequested",
                },
            },
        )
        .await
        .unwrap()
        .data
        .unwrap();
        (ticket_id, movement)
    }

    async fn reverse(f: &Fixture, ticket_id: Uuid, movement_id: Uuid) -> Option<Movement> {
        ReverseTicketStockUseCase::new(
            f.inventory.clone(),
            f.inventory.clone(),
            f.directory.clone(),
        )
        .handle(
            &Actor::system(None, f.company_id),
            ReverseTicketStockRequest {
                event: TicketStockReversalRequested {
                    ticket_id,
                    company_id: f.company_id,
                    movement_id,
                },
                inbox: inbox(),
            },
        )
        .await
        .unwrap()
        .data
    }

    fn last<E: shared_kernel::events::Event>(f: &Fixture) -> Option<E> {
        f.inventory
            .events()
            .iter()
            .rev()
            .find_map(|e| e.decode::<E>().ok().filter(|_| e.event_type == E::TYPE))
    }

    #[tokio::test]
    async fn reverses_a_ticket_and_answers_with_the_reversal() {
        let f = Fixture::new();
        let (ticket_id, entry) = posted(&f, TicketStockKind::Entry, 1_000).await;

        let reversal = reverse(&f, ticket_id, entry.id()).await.unwrap();

        assert_eq!(reversal.origin(), MovementOrigin::Reversal(entry.id()));
        assert_eq!(
            last::<TicketStockReversed>(&f).unwrap().movement_id,
            reversal.id()
        );
        let registered = last::<MovementRegistered>(&f).unwrap();
        assert_eq!(registered.reverses_id, Some(entry.id()));
        assert_eq!(registered.source_ticket_id, Some(ticket_id));
        assert_eq!(registered.reversed_kind, Some(MovementKind::Entry));
        assert_eq!(registered.reversed_transfer_purpose, None);
        assert_eq!(
            f.inventory
                .balance(f.at(&f.soybean, Some(f.partner), Some(f.harvest.id())))
                .quantity,
            0
        );
    }

    #[tokio::test]
    async fn an_already_reversed_movement_answers_with_its_reversal() {
        let f = Fixture::new();
        let (ticket_id, entry) = posted(&f, TicketStockKind::Entry, 1_000).await;
        let reversal = reverse(&f, ticket_id, entry.id()).await.unwrap();

        let again = reverse(&f, ticket_id, entry.id()).await;

        assert!(again.is_none());
        assert_eq!(
            last::<TicketStockReversed>(&f).unwrap().movement_id,
            reversal.id()
        );
        assert_eq!(f.inventory.movements().len(), 2);
    }

    #[tokio::test]
    async fn another_ticket_is_rejected() {
        let f = Fixture::new();
        let (_, entry) = posted(&f, TicketStockKind::Entry, 1_000).await;

        let wrong_ticket = reverse(&f, Uuid::now_v7(), entry.id()).await;
        let wrong_code = last::<TicketStockReversalRejected>(&f).unwrap().code;

        assert!(wrong_ticket.is_none());
        assert_eq!(wrong_code, "movement_not_found");
    }

    #[tokio::test]
    async fn reversing_a_consumed_grain_entry_takes_the_balance_negative() {
        let f = Fixture::new();
        let (ticket_id, entry) = posted(&f, TicketStockKind::Entry, 1_000).await;
        posted(&f, TicketStockKind::Exit, 600).await;

        let reversal = reverse(&f, ticket_id, entry.id()).await.unwrap();

        assert_eq!(
            last::<TicketStockReversed>(&f).unwrap().movement_id,
            reversal.id()
        );
        assert_eq!(
            f.inventory
                .balance(f.at(&f.soybean, Some(f.partner), Some(f.harvest.id())))
                .quantity,
            -1_000 + 400
        );
    }

    #[tokio::test]
    async fn reversing_a_consumed_item_entry_is_rejected_with_insufficient_stock() {
        let f = Fixture::new();
        let seed = soybean_seed(f.company_id);
        f.inventory.add_product(seed.clone());
        let ticket_id = Uuid::now_v7();
        let entry = PostTicketStockUseCase::new(
            f.inventory.clone(),
            f.inventory.clone(),
            f.inventory.clone(),
            f.directory.clone(),
        )
        .handle(
            &Actor::system(None, f.company_id),
            PostTicketStockRequest {
                event: TicketStockRequested {
                    ticket_id,
                    company_id: f.company_id,
                    kind: TicketStockKind::Entry,
                    product_id: seed.id(),
                    owner_id: Some(f.partner),
                    counterparty_id: None,
                    harvest_id: None,
                    quantity_grams: 1_000,
                    occurred_at: Utc.with_ymd_and_hms(2026, 1, 10, 15, 0, 0).unwrap(),
                },
                inbox: InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "inventory.TicketStockRequested",
                },
            },
        )
        .await
        .unwrap()
        .data
        .unwrap();
        f.inventory
            .set_balance(f.at(&seed, Some(f.partner), None), 400, 0);

        let consumed = reverse(&f, ticket_id, entry.id()).await;

        assert!(consumed.is_none());
        assert_eq!(
            last::<TicketStockReversalRejected>(&f).unwrap().code,
            "insufficient_stock"
        );
        assert_eq!(
            f.inventory
                .balance(f.at(&seed, Some(f.partner), None))
                .quantity,
            400
        );
    }

    #[tokio::test]
    async fn a_movement_whose_owner_was_purged_is_rejected() {
        let f = Fixture::new();
        posted(&f, TicketStockKind::Entry, 1_000).await;
        let (ticket_id, exit) = posted(&f, TicketStockKind::Exit, 1_000).await;
        f.directory.purge_partner(f.company_id, f.partner);

        let result = reverse(&f, ticket_id, exit.id()).await;

        assert!(result.is_none());
        assert_eq!(
            last::<TicketStockReversalRejected>(&f).unwrap().code,
            "owner_not_found"
        );
        assert!(last::<TicketStockReversed>(&f).is_none());
    }

    #[tokio::test]
    async fn a_movement_whose_owner_was_only_removed_is_reversed() {
        let f = Fixture::new();
        posted(&f, TicketStockKind::Entry, 1_000).await;
        let (ticket_id, exit) = posted(&f, TicketStockKind::Exit, 1_000).await;
        f.directory.remove_partner(f.company_id, f.partner);

        let reversal = reverse(&f, ticket_id, exit.id()).await.unwrap();

        assert_eq!(reversal.origin(), MovementOrigin::Reversal(exit.id()));
        assert!(last::<TicketStockReversalRejected>(&f).is_none());
    }
}
