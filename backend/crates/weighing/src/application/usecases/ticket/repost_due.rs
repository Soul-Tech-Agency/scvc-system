use std::sync::Arc;

use serde_json::json;
use shared_kernel::{Actor, Caller, RepositoryError, UseCaseError};

use super::repost::reposted;
use super::{AliasReaders, TicketAliasMap};
use crate::application::repositories::traits::ticket_repository::{
    Admission, TicketKey, TicketRepository,
};
use crate::application::usecases::require_system_caller;
use crate::enterprise::entities::ticket::Ticket;

const BATCH: i64 = 100;
const CAUSE: &str = "negative_balance_rollout";

pub struct RepostDueTicketsRequest;

pub struct RepostDueTicketsResponse {
    pub data: Vec<Ticket>,
}

pub struct RepostDueTicketsUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    aliases: AliasReaders,
}

impl RepostDueTicketsUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, aliases: AliasReaders) -> Self {
        Self {
            ticket_repository,
            aliases,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: RepostDueTicketsRequest,
    ) -> Result<RepostDueTicketsResponse, UseCaseError> {
        require_system_caller(caller)?;

        let mut reposted = Vec::new();
        for key in self.ticket_repository.repost_due(BATCH).await? {
            // One ticket that keeps failing must not block the others: it
            // keeps its flag and is tried again on the next run.
            match self.repost(caller, &key).await {
                Ok(Some(ticket)) => reposted.push(ticket),
                Ok(None) => {}
                Err(error) => tracing::error!(
                    ticket_id = %key.id,
                    company_id = %key.company_id,
                    %error,
                    "the rollout could not repost the ticket; it is tried again next run"
                ),
            }
        }

        Ok(RepostDueTicketsResponse { data: reposted })
    }

    async fn repost(
        &self,
        caller: &Caller,
        key: &TicketKey,
    ) -> Result<Option<Ticket>, UseCaseError> {
        let actor = Actor::system(caller.request_id(), key.company_id);
        let Some(ticket) = self
            .ticket_repository
            .find_by_id(key.company_id, key.id)
            .await?
            .filter(Ticket::awaits_rollout_repost)
        else {
            self.ticket_repository
                .clear_repost_due(key.company_id, key.id)
                .await?;
            return Ok(None);
        };
        let aliases = TicketAliasMap::load(&self.aliases, key.company_id, &[&ticket]).await?;
        let harvest_id = ticket.stock().harvest_id();
        let Admission {
            ticket,
            mut action,
            events,
            ..
        } = reposted(&actor, ticket, harvest_id, &aliases)?;
        if let Some(after) = action.after.as_mut() {
            after["cause"] = json!(CAUSE);
        }
        match self.ticket_repository.save(&ticket, &action, &events).await {
            Ok(held) => Ok(Some(held.unwrap_or(ticket))),
            Err(RepositoryError::Conflict(_)) => {
                tracing::warn!(ticket_id = %ticket.id(), "ticket changed while being reposted by the rollout");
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
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, moment, owner, system_caller};
    use crate::application::usecases::ticket::repost::{RepostTicketRequest, RepostTicketUseCase};
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn usecase(world: &World) -> RepostDueTicketsUseCase {
        RepostDueTicketsUseCase::new(world.store.clone(), world.aliases())
    }

    async fn run(world: &World) -> Vec<Ticket> {
        usecase(world)
            .handle(&system_caller(), RepostDueTicketsRequest)
            .await
            .unwrap()
            .data
    }

    async fn flagged(world: &World, external_id: &str, second_weighing_at: &str) -> Ticket {
        let mut request = world.request();
        request.external_id = external_id.to_string();
        request.second_weighing_at = moment(second_weighing_at);
        request.first_weighing_at = request.second_weighing_at - chrono::Duration::minutes(35);
        let ticket = world.import_request(request).await;
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
            ticket.mark_repost_due();
        });
        world.store.forget_writes();
        world.store.ticket(ticket.id()).unwrap()
    }

    #[tokio::test]
    async fn the_flagged_tickets_go_back_to_the_stock_once_oldest_weighing_first() {
        let world = World::new().linked();
        let later = flagged(&world, "9001", "2026-10-13T14:55:00-03:00").await;
        let older = flagged(&world, "9002", "2026-10-01T09:00:00-03:00").await;

        let reposted = run(&world).await;
        let again = run(&world).await;

        assert_eq!(
            reposted.iter().map(Ticket::id).collect::<Vec<_>>(),
            [older.id(), later.id()]
        );
        assert!(again.is_empty());
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(
            requested
                .iter()
                .map(|event| event.ticket_id)
                .collect::<Vec<_>>(),
            [older.id(), later.id()]
        );
        for ticket in [&older, &later] {
            let stored = world.store.ticket(ticket.id()).unwrap();
            assert_eq!(stored.stock().status(), StockStatus::Requested);
            assert_eq!(stored.stock().rejection(), None);
            assert!(!stored.stock().repost_due());
        }
        let actions = world.store.actions();
        assert_eq!(actions.len(), 2);
        assert!(actions.iter().all(|action| {
            action.action == "weighing.ticket.repost"
                && action.actor == CallerKind::System
                && action.company_id == Some(world.company_id)
                && action.after.as_ref().unwrap()["cause"] == CAUSE
                && action.before.as_ref().unwrap()["stock_status"] == "rejected"
        }));
    }

    #[tokio::test]
    async fn a_ticket_that_fails_keeps_its_flag_and_the_next_one_is_still_reposted() {
        let world = World::new().linked();
        let failing = flagged(&world, "9001", "2026-10-01T09:00:00-03:00").await;
        let good = flagged(&world, "9002", "2026-10-02T09:00:00-03:00").await;
        world.store.fail_saves_of(failing.id());

        let reposted = run(&world).await;

        assert_eq!(
            reposted.iter().map(Ticket::id).collect::<Vec<_>>(),
            [good.id()]
        );
        let stored = world.store.ticket(failing.id()).unwrap();
        assert_eq!(stored.stock().status(), StockStatus::Rejected);
        assert!(stored.stock().repost_due());
        assert_eq!(
            world.store.ticket(good.id()).unwrap().stock().status(),
            StockStatus::Requested
        );
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].ticket_id, good.id());
    }

    #[tokio::test]
    async fn the_ticket_keeps_the_harvest_its_user_chose() {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Rejected).await;
        RepostTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &owner(world.company_id),
                RepostTicketRequest {
                    id: ticket.id(),
                    harvest_id: Some(Some(world.harvest)),
                    post_anyway: false,
                },
            )
            .await
            .unwrap();
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
            ticket.mark_repost_due();
        });
        world.store.forget_writes();

        run(&world).await;

        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].harvest_id, Some(world.harvest));
    }

    #[tokio::test]
    async fn a_ticket_of_a_harvest_already_closed_is_reposted_too() {
        use crate::application::usecases::fixtures::{inbox, system};
        use crate::application::usecases::ticket::repost_surplus::{
            RepostSurplusTicketsRequest, RepostSurplusTicketsUseCase,
        };

        let world = World::new().linked();
        let in_closed = flagged(&world, "9001", "2026-10-01T09:00:00-03:00").await;
        RepostTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &owner(world.company_id),
                RepostTicketRequest {
                    id: in_closed.id(),
                    harvest_id: Some(Some(world.harvest)),
                    post_anyway: false,
                },
            )
            .await
            .unwrap();
        world.store.update_ticket(in_closed.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
            ticket.mark_repost_due();
        });
        let sobra = flagged(&world, "9002", "2026-10-02T09:00:00-03:00").await;
        world
            .store
            .update_ticket(sobra.id(), Ticket::drop_repost_due);
        // The harvest is closed: its sobra técnica (own stock) was reposted.
        RepostSurplusTicketsUseCase::new(world.store.clone(), world.aliases())
            .handle(
                &system(world.company_id),
                RepostSurplusTicketsRequest {
                    harvest_id: world.harvest,
                    ticket_ids: vec![sobra.id()],
                    inbox: inbox("weighing.HarvestSurplusRecorded"),
                },
            )
            .await
            .unwrap();
        world.store.forget_writes();

        let reposted = run(&world).await;

        assert_eq!(
            reposted.iter().map(Ticket::id).collect::<Vec<_>>(),
            [in_closed.id()]
        );
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].ticket_id, in_closed.id());
        assert_eq!(requested[0].harvest_id, Some(world.harvest));
        assert!(
            !world
                .store
                .ticket(in_closed.id())
                .unwrap()
                .stock()
                .repost_due()
        );
    }

    #[tokio::test]
    async fn a_ticket_whose_undoing_was_refused_is_never_flagged_nor_reposted() {
        let world = World::new().linked();
        let mut request = world.request();
        request.direction = "inbound".to_string();
        let entry = world.import_request(request).await;
        world.store.update_ticket(entry.id(), |ticket| {
            ticket.record_posted(Uuid::now_v7(), None);
            ticket.revert().unwrap();
            ticket.record_reversal_rejected("insufficient_stock", None);
        });
        world.store.forget_writes();

        let reposted = run(&world).await;

        assert!(reposted.is_empty());
        let stored = world.store.ticket(entry.id()).unwrap();
        assert_eq!(stored.stock().status(), StockStatus::Posted);
        assert_eq!(stored.stock().rejection(), Some("insufficient_stock"));
        assert!(!stored.awaits_rollout_repost());
        assert!(world.store.published::<TicketStockRequested>().is_empty());
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_ticket_changed_meanwhile_or_removed_is_only_unflagged() {
        let world = World::new().linked();
        let posted = world.ticket_in(StockStatus::Posted).await;
        let removed = flagged(&world, "9002", "2026-10-02T09:00:00-03:00").await;
        let mut request = world.request();
        request.external_id = "9003".to_string();
        let other_code = world.import_request(request).await;
        world
            .store
            .update_ticket(posted.id(), Ticket::mark_repost_due);
        world.store.update_ticket(removed.id(), |ticket| {
            ticket.remove_for_test();
        });
        world.store.update_ticket(other_code.id(), |ticket| {
            ticket.record_rejected("product_not_found");
            ticket.mark_repost_due();
        });
        world.store.forget_writes();

        let reposted = run(&world).await;

        assert!(reposted.is_empty());
        assert!(world.store.published::<TicketStockRequested>().is_empty());
        assert!(world.store.actions().is_empty());
        for ticket in [&posted, &removed, &other_code] {
            assert!(
                !world
                    .store
                    .ticket(ticket.id())
                    .unwrap()
                    .stock()
                    .repost_due()
            );
        }
        assert_eq!(
            world
                .store
                .ticket(other_code.id())
                .unwrap()
                .stock()
                .rejection(),
            Some("product_not_found")
        );
        assert_eq!(
            world.store.ticket(posted.id()).unwrap().stock().status(),
            StockStatus::Posted
        );
    }

    #[tokio::test]
    async fn a_ticket_refused_again_is_never_retried() {
        let world = World::new().linked();
        let ticket = flagged(&world, "9001", "2026-10-01T09:00:00-03:00").await;
        run(&world).await;
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected("insufficient_stock");
        });
        world.store.forget_writes();

        let again = run(&world).await;

        assert!(again.is_empty());
        assert!(world.store.published::<TicketStockRequested>().is_empty());
        assert_eq!(
            world.store.ticket(ticket.id()).unwrap().stock().status(),
            StockStatus::Rejected
        );
    }

    #[tokio::test]
    async fn a_ticket_whose_links_are_gone_waits_for_them_unflagged() {
        let world = World::new().linked();
        let ticket = flagged(&world, "9001", "2026-10-01T09:00:00-03:00").await;
        world
            .store
            .update_product_alias(world.product_alias_of("3").id(), |alias| {
                alias.relink(None).unwrap()
            });

        let reposted = run(&world).await;

        assert_eq!(reposted.len(), 1);
        let stored = world.store.ticket(ticket.id()).unwrap();
        assert_eq!(stored.stock().status(), StockStatus::AwaitingLinks);
        assert!(!stored.stock().repost_due());
        assert!(world.store.published::<TicketStockRequested>().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let world = World::new().linked();
        let error = usecase(&world)
            .handle(
                &Caller::new(None, CallerKind::User(Uuid::now_v7())),
                RepostDueTicketsRequest,
            )
            .await
            .err()
            .unwrap();

        assert!(matches!(error, UseCaseError::Forbidden(_)));
    }
}
