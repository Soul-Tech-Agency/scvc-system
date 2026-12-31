use std::sync::Arc;
use std::time::Instant;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, RepositoryError, UseCaseError};

use super::repost_due::{GIVE_UP_AFTER, Run};
use super::{AliasReaders, TicketAliasMap, stock_json, stock_requested};
use crate::application::repositories::traits::ticket_repository::{TicketKey, TicketRepository};
use crate::application::usecases::require_system_caller;
use crate::enterprise::entities::ticket::Ticket;

const BATCH: i64 = 100;

pub struct RequestTicketStockRequest;

pub struct RequestTicketStockResponse {
    pub data: Vec<Ticket>,
    /// The failures the run went on after.
    pub failures: Vec<UseCaseError>,
}

pub struct RequestTicketStockUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    alias_readers: AliasReaders,
}

impl RequestTicketStockUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, alias_readers: AliasReaders) -> Self {
        Self {
            ticket_repository,
            alias_readers,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: RequestTicketStockRequest,
    ) -> Result<RequestTicketStockResponse, UseCaseError> {
        require_system_caller(caller)?;

        let mut run = Run::new(GIVE_UP_AFTER);
        let mut after = None;
        loop {
            let keys = self
                .ticket_repository
                .awaiting_complete(after, BATCH)
                .await?;
            for key in &keys {
                if run.gave_up {
                    break;
                }
                let started = Instant::now();
                let result = self.request(caller, key).await;
                run.record(key, started, result);
            }
            if run.gave_up || keys.len() < BATCH as usize {
                break;
            }
            after = keys.last().copied();
        }

        let (data, failures) = run.finish("tickets could not be sent to the stock");
        Ok(RequestTicketStockResponse { data, failures })
    }

    async fn request(
        &self,
        caller: &Caller,
        key: &TicketKey,
    ) -> Result<Option<Ticket>, UseCaseError> {
        let actor = Actor::system(caller.request_id(), key.company_id);
        let Some(mut ticket) = self
            .ticket_repository
            .find_by_id(key.company_id, key.id)
            .await?
        else {
            return Ok(None);
        };
        let aliases = TicketAliasMap::load(&self.alias_readers, key.company_id, &[&ticket]).await?;
        let before = stock_json(&ticket);
        let request = ticket.request_stock(&aliases.links(&ticket));
        if request.is_none() && !ticket.waits_for_approval() {
            return Ok(None);
        }
        let events: Vec<_> = request
            .map(|request| stock_requested(&actor, &ticket, request))
            .into_iter()
            .collect();
        let action = ActionPerformed::new(
            &actor,
            "weighing.ticket.request_stock",
            "ticket",
            ticket.id(),
        )
        .before(before)
        .after(stock_json(&ticket));
        match self.ticket_repository.save(&ticket, &action, &events).await {
            Ok(held) => Ok(Some(held.unwrap_or(ticket))),
            Err(RepositoryError::Conflict(_)) => {
                tracing::warn!(ticket_id = %ticket.id(), "ticket changed while being sent to the stock");
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use shared_kernel::events::TicketStockRequested;
    use shared_kernel::value_objects::PartnerType;
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, decimal, moment, owner, system_caller};
    use crate::application::usecases::ticket::register_manual::{
        RegisterManualTicketRequest, RegisterManualTicketUseCase,
    };
    use crate::enterprise::entities::ticket::TicketLinks;
    use crate::enterprise::value_objects::participant_link::ParticipantLink;
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn usecase(world: &World) -> RequestTicketStockUseCase {
        RequestTicketStockUseCase::new(world.store.clone(), world.aliases())
    }

    #[tokio::test]
    async fn awaiting_tickets_whose_links_are_now_complete_go_to_the_stock_oldest_first() {
        let world = World::new();
        let later = world.import(&owner(world.company_id)).await;
        let mut request = world.request();
        request.external_id = "8000".to_string();
        request.first_weighing_at = moment("2020-01-01T08:00:00-03:00");
        request.second_weighing_at = moment("2020-01-01T09:00:00-03:00");
        let older = world.import_request(request).await;
        world
            .store
            .update_product_alias(world.product_alias_of("3").id(), |alias| {
                alias.relink(Some(world.soybean)).unwrap()
            });
        world
            .store
            .update_participant_alias(world.alias_of(PartnerType::Producer, "15").id(), |alias| {
                alias.relink(ParticipantLink::OwnStock).unwrap()
            });
        world.store.forget_writes();

        let requested = usecase(&world)
            .handle(&system_caller(), RequestTicketStockRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(
            requested.iter().map(Ticket::id).collect::<Vec<_>>(),
            [older.id(), later.id()]
        );
        let events = world.store.published::<TicketStockRequested>();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].ticket_id, older.id());
        assert_eq!(events[0].owner_id, None);
        let actions = world.store.actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].action, "weighing.ticket.request_stock");
        assert_eq!(actions[0].actor, CallerKind::System);
        assert_eq!(actions[0].company_id, Some(world.company_id));
        assert_eq!(
            world.store.ticket(later.id()).unwrap().stock().status(),
            StockStatus::Requested
        );
    }

    #[tokio::test]
    async fn a_ticket_waiting_for_links_goes_to_the_stock_at_its_final_weight() {
        let world = World::new();
        let mut request = world.request();
        request.tare_weight_kg = 15_000;
        request.gross_weight_kg = 49_300;
        request.discounts[0].weight_kg = decimal("857.5");
        let waiting = world.import_request(request).await;
        assert_eq!(waiting.stock().weight_grams(), None);
        world
            .store
            .update_product_alias(world.product_alias_of("3").id(), |alias| {
                alias.relink(Some(world.soybean)).unwrap()
            });
        world
            .store
            .update_participant_alias(world.alias_of(PartnerType::Producer, "15").id(), |alias| {
                alias.relink(ParticipantLink::OwnStock).unwrap()
            });
        world.store.forget_writes();

        usecase(&world)
            .handle(&system_caller(), RequestTicketStockRequest)
            .await
            .unwrap();

        let events = world.store.published::<TicketStockRequested>();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].quantity_grams, 33_442_500);
        let stored = world.store.ticket(waiting.id()).unwrap();
        assert_eq!(stored.stock().weight_grams(), Some(33_442_500));
        let action = &world.store.actions()[0];
        assert!(action.before.as_ref().unwrap()["stock_weight_kg"].is_null());
        assert_eq!(action.after.as_ref().unwrap()["stock_weight_kg"], "33442.5");
    }

    #[tokio::test]
    async fn a_manual_ticket_nobody_approved_leaves_the_links_queue_to_wait_and_asks_for_no_stock()
    {
        let world = World::new();
        let ticket = RegisterManualTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &owner(world.company_id),
                RegisterManualTicketRequest {
                    retry: None,
                    direction: "inbound".to_string(),
                    product_id: world.soybean,
                    partners: vec![(PartnerType::Producer, world.magno)],
                    own_stock: false,
                    gross_weight_kg: 45_000,
                    tare_weight_kg: 15_000,
                    discounts: Vec::new(),
                    first_weighing_at: None,
                    second_weighing_at: moment("2026-10-13T09:20:00-03:00"),
                    tractor_plate: Some("ABC1D23".to_string()),
                    trailer_plates: Vec::new(),
                    harvest_id: None,
                    reason: Some("paper_ticket".to_string()),
                    reason_text: None,
                    source_document: None,
                    weight_confirmed: false,
                },
            )
            .await
            .unwrap()
            .data;
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket
                .approve_manual(Uuid::now_v7(), chrono::Utc::now(), &TicketLinks::default())
                .unwrap();
            ticket.ask_approval_again(true, true);
        });
        assert_eq!(
            world.store.ticket(ticket.id()).unwrap().stock().status(),
            StockStatus::AwaitingLinks
        );
        world.store.forget_writes();

        for left in [1, 0] {
            let answered = usecase(&world)
                .handle(&system_caller(), RequestTicketStockRequest)
                .await
                .unwrap()
                .data;
            assert_eq!(answered.len(), left);
        }

        let stored = world.store.ticket(ticket.id()).unwrap();
        assert!(stored.waits_for_approval());
        assert!(world.store.events().is_empty());
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(
            actions[0].after.as_ref().unwrap()["stock_rejection"],
            "awaiting_approval"
        );
    }

    #[tokio::test]
    async fn a_ticket_that_fails_keeps_waiting_and_the_next_one_still_goes_to_the_stock() {
        let world = World::new();
        let failing = world.import(&owner(world.company_id)).await;
        let mut request = world.request();
        request.external_id = "9002".to_string();
        request.second_weighing_at += chrono::Duration::minutes(1);
        let next = world.import_request(request).await;
        world
            .store
            .update_product_alias(world.product_alias_of("3").id(), |alias| {
                alias.relink(Some(world.soybean)).unwrap()
            });
        world
            .store
            .update_participant_alias(world.alias_of(PartnerType::Producer, "15").id(), |alias| {
                alias.relink(ParticipantLink::OwnStock).unwrap()
            });
        world.store.fail_saves_of(failing.id());

        let response = usecase(&world)
            .handle(&system_caller(), RequestTicketStockRequest)
            .await
            .unwrap();

        assert_eq!(response.failures.len(), 1);
        assert_eq!(
            response.data.iter().map(Ticket::id).collect::<Vec<_>>(),
            [next.id()]
        );
        assert_eq!(
            world.store.ticket(failing.id()).unwrap().stock().status(),
            StockStatus::AwaitingLinks
        );
    }

    #[tokio::test]
    async fn incomplete_links_and_removed_tickets_are_left_alone() {
        let world = World::new();
        let removed = world.import(&owner(world.company_id)).await;
        let mut request = world.request();
        request.external_id = "9002".to_string();
        request.participants.remove(0);
        let without_producer = world.import_request(request).await;
        world
            .store
            .update_product_alias(world.product_alias_of("3").id(), |alias| {
                alias.relink(Some(world.soybean)).unwrap()
            });
        world
            .store
            .update_participant_alias(world.alias_of(PartnerType::Producer, "15").id(), |alias| {
                alias.relink(ParticipantLink::Partner(world.magno)).unwrap()
            });
        world
            .store
            .update_ticket(removed.id(), |ticket| ticket.remove_for_test());
        world.store.forget_writes();

        let requested = usecase(&world)
            .handle(&system_caller(), RequestTicketStockRequest)
            .await
            .unwrap()
            .data;

        assert!(requested.is_empty());
        assert!(world.store.events().is_empty());
        assert_eq!(
            world
                .store
                .ticket(without_producer.id())
                .unwrap()
                .stock()
                .status(),
            StockStatus::AwaitingLinks
        );
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &Caller::new(None, CallerKind::User(Uuid::now_v7())),
                    RequestTicketStockRequest
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }

    #[tokio::test]
    async fn a_backlog_larger_than_a_batch_is_sent_once_each_oldest_first() {
        let world = World::new();
        let mut expected = Vec::new();
        for index in 0..250 {
            let mut request = world.request();
            request.external_id = format!("{}", 5000 + index);
            request.second_weighing_at =
                moment("2026-10-13T10:00:00-03:00") + chrono::Duration::minutes(index);
            request.first_weighing_at = request.second_weighing_at - chrono::Duration::minutes(5);
            expected.push(world.import_request(request).await.id());
        }
        world
            .store
            .update_product_alias(world.product_alias_of("3").id(), |alias| {
                alias.relink(Some(world.soybean)).unwrap()
            });
        world
            .store
            .update_participant_alias(world.alias_of(PartnerType::Producer, "15").id(), |alias| {
                alias.relink(ParticipantLink::Partner(world.magno)).unwrap()
            });
        world.store.forget_writes();

        let first = usecase(&world)
            .handle(&system_caller(), RequestTicketStockRequest)
            .await
            .unwrap()
            .data;
        let second = usecase(&world)
            .handle(&system_caller(), RequestTicketStockRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(first.iter().map(Ticket::id).collect::<Vec<_>>(), expected);
        assert!(second.is_empty());
        let events = world.store.published::<TicketStockRequested>();
        assert_eq!(events.len(), 250);
        assert!(
            events
                .windows(2)
                .all(|pair| pair[0].occurred_at < pair[1].occurred_at)
        );
        assert_eq!(world.store.actions().len(), 250);
    }

    #[tokio::test]
    async fn the_job_leaves_every_other_status_alone_even_with_the_links_complete() {
        let world = World::new().linked();
        let mut tickets = Vec::new();
        for status in [
            StockStatus::Requested,
            StockStatus::Posted,
            StockStatus::Rejected,
            StockStatus::ReversalRequested,
            StockStatus::Reverted,
        ] {
            let mut request = world.request();
            request.external_id = format!("{status:?}");
            let ticket = world.import_request(request).await;
            world
                .store
                .update_ticket(ticket.id(), |ticket| match status {
                    StockStatus::Posted => {
                        ticket.record_posted(Uuid::now_v7(), None);
                    }
                    StockStatus::Rejected => {
                        ticket.record_rejected("insufficient_stock");
                    }
                    StockStatus::ReversalRequested => {
                        ticket.record_posted(Uuid::now_v7(), None);
                        ticket.revert().unwrap();
                    }
                    StockStatus::Reverted => {
                        ticket.record_posted(Uuid::now_v7(), None);
                        ticket.revert().unwrap();
                        ticket.record_reversed();
                    }
                    _ => {}
                });
            tickets.push(world.store.ticket(ticket.id()).unwrap());
        }
        let mut third_party = world.request();
        third_party.external_id = "avulsa".to_string();
        third_party.third_party = true;
        tickets.push(world.import_request(third_party).await);
        world.store.forget_writes();

        let requested = usecase(&world)
            .handle(&system_caller(), RequestTicketStockRequest)
            .await
            .unwrap()
            .data;

        assert!(requested.is_empty());
        assert!(world.store.events().is_empty());
        assert!(world.store.actions().is_empty());
        for ticket in tickets {
            assert_eq!(world.store.ticket(ticket.id()).unwrap(), ticket);
        }
    }

    #[tokio::test]
    async fn a_ticket_deleted_at_the_scale_before_reaching_the_stock_never_enters_it() {
        let world = World::new();
        let deleted = world.import(&owner(world.company_id)).await;
        world.detect_removal(deleted.id());
        world
            .store
            .update_product_alias(world.product_alias_of("3").id(), |alias| {
                alias.relink(Some(world.soybean)).unwrap()
            });
        world
            .store
            .update_participant_alias(world.alias_of(PartnerType::Producer, "15").id(), |alias| {
                alias.relink(ParticipantLink::OwnStock).unwrap()
            });
        world.store.forget_writes();

        let requested = usecase(&world)
            .handle(&system_caller(), RequestTicketStockRequest)
            .await
            .unwrap()
            .data;

        assert!(requested.is_empty());
        assert!(world.store.events().is_empty());
        assert_eq!(
            world.store.ticket(deleted.id()).unwrap().stock().status(),
            StockStatus::AwaitingLinks
        );
    }
}
