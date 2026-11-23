use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, InboxEntry, TicketStockPosted, TicketStockRejected,
    TicketStockRequested,
};
use shared_kernel::value_objects::{MovementKind, TicketStockKind};
use shared_kernel::{Actor, UseCaseError};

use super::{brasilia_date, not_after_now, registered, require_system, snapshot, subject_ids};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::{
    HarvestChoice, HarvestRepository, MovementEvents, MovementRepository, Outcome,
    ProductRepository, Refusal, WriteExtra, single_action,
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
            return self.reject(actor, &event, "invalid_quantity", inbox).await;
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
        if event.kind == TicketStockKind::Exit
            && let Some(counterparty_id) = event.counterparty_id
            && !self.partners.exists(company_id, counterparty_id).await?
        {
            return self
                .reject(actor, &event, "counterparty_not_found", inbox)
                .await;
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
        let action = single_action(move |saved: &[Movement]| match saved.first() {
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

#[cfg(test)]
mod tests {
    use chrono::{DateTime, TimeZone};
    use shared_kernel::events::MovementRegistered;
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::movement::register::tests::Fixture;
    use crate::application::usecases::support::{is_forbidden, owner};
    use crate::enterprise::entities::Harvest;
    use crate::enterprise::entities::harvest::tests::date;
    use crate::enterprise::entities::product::tests::soybean_seed;
    use crate::enterprise::value_objects::Crop;

    pub(crate) fn inbox() -> InboxEntry {
        InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "inventory.TicketStockRequested",
        }
    }

    fn at(day: &str) -> DateTime<Utc> {
        let date: chrono::NaiveDate = day.parse().unwrap();
        Utc.from_utc_datetime(&date.and_hms_opt(15, 0, 0).unwrap())
    }

    fn ticket(
        f: &Fixture,
        kind: TicketStockKind,
        quantity: i64,
        day: &str,
    ) -> TicketStockRequested {
        TicketStockRequested {
            ticket_id: Uuid::now_v7(),
            company_id: f.company_id,
            kind,
            product_id: f.soybean.id(),
            owner_id: Some(f.partner),
            counterparty_id: None,
            harvest_id: None,
            quantity_grams: quantity,
            occurred_at: at(day),
        }
    }

    fn usecase(f: &Fixture) -> PostTicketStockUseCase {
        PostTicketStockUseCase::new(
            f.inventory.clone(),
            f.inventory.clone(),
            f.inventory.clone(),
            f.directory.clone(),
        )
    }

    async fn post(f: &Fixture, event: TicketStockRequested) -> Option<Movement> {
        usecase(f)
            .handle(
                &Actor::system(None, f.company_id),
                PostTicketStockRequest {
                    event,
                    inbox: inbox(),
                },
            )
            .await
            .unwrap()
            .data
    }

    fn last_types(f: &Fixture) -> Vec<String> {
        f.inventory
            .events()
            .iter()
            .map(|e| e.event_type.clone())
            .collect()
    }

    fn rejection(f: &Fixture) -> Option<String> {
        f.inventory
            .events()
            .iter()
            .rev()
            .find_map(|e| e.decode::<TicketStockRejected>().ok())
            .map(|r| r.code)
    }

    #[tokio::test]
    async fn an_inbound_ticket_goes_to_the_harvest_containing_its_date() {
        let f = Fixture::new();
        let event = ticket(&f, TicketStockKind::Entry, 30_000_000, "2026-01-10");
        let ticket_id = event.ticket_id;

        let movement = post(&f, event).await.unwrap();

        assert_eq!(movement.lines()[0].harvest_id, Some(f.harvest.id()));
        assert_eq!(movement.origin(), MovementOrigin::Ticket(ticket_id));
        assert_eq!(
            f.inventory
                .balance(f.at(&f.soybean, Some(f.partner), Some(f.harvest.id())))
                .quantity,
            30_000_000
        );
        assert_eq!(
            last_types(&f),
            vec!["MovementRegistered", "TicketStockPosted"]
        );
        let registered = f.inventory.events()[0]
            .decode::<MovementRegistered>()
            .unwrap();
        assert_eq!(registered.source_ticket_id, Some(ticket_id));
        let posted = f.inventory.events()[1]
            .decode::<TicketStockPosted>()
            .unwrap();
        assert_eq!(posted.movement_id, movement.id());
        assert_eq!(f.inventory.state().inbox.len(), 1);
    }

    #[tokio::test]
    async fn an_inbound_ticket_out_of_every_harvest_goes_without_one() {
        let f = Fixture::new();

        let movement = post(&f, ticket(&f, TicketStockKind::Entry, 1_000, "2026-06-10"))
            .await
            .unwrap();

        assert_eq!(movement.lines()[0].harvest_id, None);
    }

    #[tokio::test]
    async fn a_harvest_date_is_taken_in_brasilia_time() {
        let f = Fixture::new();
        let mut event = ticket(&f, TicketStockKind::Entry, 1_000, "2026-05-01");
        event.occurred_at = Utc.with_ymd_and_hms(2026, 5, 1, 2, 0, 0).unwrap();

        let movement = post(&f, event).await.unwrap();

        assert_eq!(movement.lines()[0].harvest_id, Some(f.harvest.id()));
    }

    #[tokio::test]
    async fn an_outbound_ticket_takes_the_latest_harvest_with_enough_then_sem_safra() {
        let f = Fixture::new();
        let older = Harvest::new(
            f.company_id,
            "Soja 2024/25",
            Crop::Soybean,
            date("2024-09-01"),
            date("2025-04-30"),
        )
        .unwrap();
        f.inventory.add_harvest(older.clone());
        f.inventory
            .set_balance(f.at(&f.soybean, Some(f.partner), Some(older.id())), 100, 0);
        f.inventory.set_balance(
            f.at(&f.soybean, Some(f.partner), Some(f.harvest.id())),
            40,
            0,
        );
        f.inventory
            .set_balance(f.at(&f.soybean, Some(f.partner), None), 500, 0);

        let newest = post(&f, ticket(&f, TicketStockKind::Exit, 40, "2026-02-01"))
            .await
            .unwrap();
        let older_one = post(&f, ticket(&f, TicketStockKind::Exit, 60, "2026-02-01"))
            .await
            .unwrap();
        let sem_safra = post(&f, ticket(&f, TicketStockKind::Exit, 300, "2026-02-01"))
            .await
            .unwrap();
        let before_newest = post(&f, ticket(&f, TicketStockKind::Exit, 10, "2025-05-01"))
            .await
            .unwrap();

        assert_eq!(newest.lines()[0].harvest_id, Some(f.harvest.id()));
        assert_eq!(older_one.lines()[0].harvest_id, Some(older.id()));
        assert_eq!(sem_safra.lines()[0].harvest_id, None);
        assert_eq!(before_newest.lines()[0].harvest_id, Some(older.id()));
        let registered = f.inventory.events()[0]
            .decode::<MovementRegistered>()
            .unwrap();
        assert_eq!(registered.changes[0].harvest_id, Some(f.harvest.id()));
    }

    fn balance_of(f: &Fixture, harvest_id: Option<Uuid>) -> i64 {
        f.inventory
            .balance(f.at(&f.soybean, Some(f.partner), harvest_id))
            .quantity
    }

    #[tokio::test]
    async fn an_outbound_grain_ticket_beyond_every_balance_takes_the_latest_harvest_negative() {
        let f = Fixture::new();
        f.inventory.set_balance(
            f.at(&f.soybean, Some(f.partner), Some(f.harvest.id())),
            6_000_000,
            0,
        );

        let movement = post(
            &f,
            ticket(&f, TicketStockKind::Exit, 18_000_000, "2026-02-01"),
        )
        .await
        .unwrap();

        assert_eq!(movement.lines().len(), 1);
        assert_eq!(movement.lines()[0].harvest_id, Some(f.harvest.id()));
        assert_eq!(movement.lines()[0].quantity, -18_000_000);
        assert_eq!(balance_of(&f, Some(f.harvest.id())), -12_000_000);
        assert_eq!(
            last_types(&f),
            vec!["MovementRegistered", "TicketStockPosted"]
        );
        assert_eq!(rejection(&f), None);
    }

    #[tokio::test]
    async fn an_outbound_grain_ticket_before_every_harvest_goes_negative_sem_safra() {
        let f = Fixture::new();
        f.inventory
            .set_balance(f.at(&f.soybean, Some(f.partner), None), 1_000, 0);

        let movement = post(&f, ticket(&f, TicketStockKind::Exit, 5_000, "2025-06-01"))
            .await
            .unwrap();

        assert_eq!(movement.lines()[0].harvest_id, None);
        assert_eq!(balance_of(&f, None), -4_000);
        assert_eq!(balance_of(&f, Some(f.harvest.id())), 0);
    }

    #[tokio::test]
    async fn an_outbound_grain_ticket_with_a_chosen_harvest_takes_it_even_negative() {
        let f = Fixture::new();
        f.inventory
            .set_balance(f.at(&f.soybean, Some(f.partner), None), 50_000, 0);
        let mut event = ticket(&f, TicketStockKind::Exit, 10_000, "2026-02-01");
        event.harvest_id = Some(f.harvest.id());

        let movement = post(&f, event).await.unwrap();

        assert_eq!(movement.lines()[0].harvest_id, Some(f.harvest.id()));
        assert_eq!(balance_of(&f, Some(f.harvest.id())), -10_000);
        assert_eq!(balance_of(&f, None), 50_000);
    }

    #[tokio::test]
    async fn an_outbound_ticket_of_an_item_in_kg_without_stock_is_rejected() {
        let f = Fixture::new();
        let seed = soybean_seed(f.company_id);
        f.inventory.add_product(seed.clone());
        f.inventory
            .set_balance(f.at(&seed, Some(f.partner), None), 1_000, 0);
        let mut event = ticket(&f, TicketStockKind::Exit, 1_001, "2026-02-01");
        event.product_id = seed.id();

        let movement = post(&f, event).await;

        assert!(movement.is_none());
        assert_eq!(rejection(&f).as_deref(), Some("insufficient_stock"));
        assert!(f.inventory.movements().is_empty());
        assert_eq!(
            f.inventory
                .balance(f.at(&seed, Some(f.partner), None))
                .quantity,
            1_000
        );
    }

    #[tokio::test]
    async fn an_inbound_ticket_adds_to_a_negative_grain_balance() {
        let f = Fixture::new();
        f.inventory.set_balance(
            f.at(&f.soybean, Some(f.partner), Some(f.harvest.id())),
            -6_000_000,
            0,
        );

        post(
            &f,
            ticket(&f, TicketStockKind::Entry, 18_000_000, "2026-01-10"),
        )
        .await
        .unwrap();

        assert_eq!(balance_of(&f, Some(f.harvest.id())), 12_000_000);
    }

    #[tokio::test]
    async fn rejects_in_the_documented_order() {
        let f = Fixture::new();
        let mut unknown_product = ticket(&f, TicketStockKind::Entry, 1, "2026-01-10");
        unknown_product.product_id = Uuid::now_v7();
        let mut liters = ticket(&f, TicketStockKind::Entry, 1, "2026-01-10");
        liters.product_id = f.diesel.id();
        let mut unknown_owner = ticket(&f, TicketStockKind::Entry, 1, "2026-01-10");
        unknown_owner.owner_id = Some(Uuid::now_v7());
        let zero = ticket(&f, TicketStockKind::Entry, 0, "2026-01-10");
        let too_much = ticket(&f, TicketStockKind::Exit, MAX_AMOUNT + 1, "2026-01-10");
        let mut unknown_buyer = ticket(&f, TicketStockKind::Exit, 1, "2026-01-10");
        unknown_buyer.counterparty_id = Some(Uuid::now_v7());
        let corn = Harvest::new(
            f.company_id,
            "Milho",
            Crop::Corn,
            date("2026-01-01"),
            date("2026-06-30"),
        )
        .unwrap();
        f.inventory.add_harvest(corn.clone());
        let mut other_crop = ticket(&f, TicketStockKind::Entry, 1, "2026-01-10");
        other_crop.harvest_id = Some(corn.id());

        for (event, code) in [
            (zero, "invalid_quantity"),
            (too_much, "invalid_quantity"),
            (unknown_product, "product_not_found"),
            (liters, "product_unit_not_kilogram"),
            (unknown_owner, "owner_not_found"),
            (unknown_buyer, "counterparty_not_found"),
            (other_crop, "harvest_not_found"),
        ] {
            assert!(post(&f, event).await.is_none());
            assert_eq!(rejection(&f).as_deref(), Some(code));
        }
        assert!(f.inventory.movements().is_empty());
        assert!(f.inventory.actions().is_empty());
        assert_eq!(f.inventory.state().inbox.len(), 7);
    }

    #[tokio::test]
    async fn a_known_buyer_goes_on_the_exit_and_an_inbound_buyer_is_ignored() {
        let f = Fixture::new();
        let buyer = Uuid::now_v7();
        f.directory.add_partner(f.company_id, buyer);
        f.inventory
            .set_balance(f.at(&f.soybean, Some(f.partner), None), 10, 0);
        let mut exit = ticket(&f, TicketStockKind::Exit, 5, "2026-06-10");
        exit.counterparty_id = Some(buyer);
        let mut entry = ticket(&f, TicketStockKind::Entry, 5, "2026-06-10");
        entry.counterparty_id = Some(Uuid::now_v7());

        let sold = post(&f, exit).await.unwrap();
        let received = post(&f, entry).await.unwrap();

        assert_eq!(sold.counterparty_id(), Some(buyer));
        assert_eq!(received.counterparty_id(), None);
    }

    #[tokio::test]
    async fn a_redelivered_event_writes_nothing_more() {
        let f = Fixture::new();
        let event = ticket(&f, TicketStockKind::Entry, 1_000, "2026-01-10");
        let entry = inbox();
        let request = |event: TicketStockRequested| PostTicketStockRequest {
            event,
            inbox: entry.clone(),
        };
        let usecase = usecase(&f);
        let actor = Actor::system(None, f.company_id);

        usecase
            .handle(&actor, request(event.clone()))
            .await
            .unwrap();
        let again = usecase.handle(&actor, request(event)).await.unwrap();

        assert!(again.data.is_none());
        assert_eq!(f.inventory.movements().len(), 1);
        assert_eq!(f.inventory.events().len(), 2);
    }

    #[tokio::test]
    async fn a_future_ticket_is_dated_now_and_only_system_posts() {
        let f = Fixture::new();
        let mut event = ticket(&f, TicketStockKind::Entry, 1_000, "2026-01-10");
        event.occurred_at = Utc::now() + chrono::Duration::days(3);

        let movement = post(&f, event.clone()).await.unwrap();
        let forbidden = usecase(&f)
            .handle(
                &owner(f.company_id),
                PostTicketStockRequest {
                    event,
                    inbox: inbox(),
                },
            )
            .await;

        assert!(movement.occurred_at() <= Utc::now());
        assert!(is_forbidden(&forbidden));
    }
}
