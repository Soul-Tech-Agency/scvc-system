use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::repost::reposted;
use super::{AliasReaders, TicketAliasMap, stock_json};
use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::stock_status::StockStatus;

pub struct RepostSurplusTicketsRequest {
    pub harvest_id: Uuid,
    pub ticket_ids: Vec<Uuid>,
    pub inbox: InboxEntry,
}

pub struct RepostSurplusTicketsResponse {
    pub data: Vec<Ticket>,
}

pub struct RepostSurplusTicketsUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    aliases: AliasReaders,
}

impl RepostSurplusTicketsUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, aliases: AliasReaders) -> Self {
        Self {
            ticket_repository,
            aliases,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RepostSurplusTicketsRequest,
    ) -> Result<RepostSurplusTicketsResponse, UseCaseError> {
        require_system(actor)?;

        let mut tickets = Vec::new();
        for id in crate::application::usecases::unique(request.ticket_ids) {
            if let Some(ticket) = self
                .ticket_repository
                .find_by_id(actor.company_id(), id)
                .await?
                .filter(|ticket| {
                    ticket.stock().status() == StockStatus::Rejected
                        && matches!(
                            ticket.stock().rejection(),
                            Some("insufficient_stock" | "period_closed")
                        )
                })
            {
                tickets.push(ticket);
            }
        }
        let ids: Vec<Uuid> = tickets.iter().map(Ticket::id).collect();
        let held = self
            .ticket_repository
            .old_ones_in_review(actor.company_id(), &ids)
            .await?;
        tickets.retain(|ticket| {
            ticket.ensure_repostable().is_ok()
                && held.iter().all(|held| held.ticket_id != ticket.id())
        });
        let aliases = TicketAliasMap::load(
            &self.aliases,
            actor.company_id(),
            &tickets.iter().collect::<Vec<_>>(),
        )
        .await?;
        let reposts = tickets
            .into_iter()
            .map(|mut ticket| {
                // The closing counted these loads, so a "Sem safra" chosen after it gives way.
                let before = stock_json(&ticket);
                ticket.forget_without_harvest();
                let mut repost = reposted(actor, ticket, Some(request.harvest_id), &aliases)?;
                repost.action.before = Some(before);
                Ok::<_, UseCaseError>(repost)
            })
            .collect::<Result<Vec<_>, _>>()?;

        let applied = self
            .ticket_repository
            .answer_reposts(&request.inbox, &reposts)
            .await?;

        Ok(RepostSurplusTicketsResponse {
            data: if applied {
                reposts.into_iter().map(|repost| repost.ticket).collect()
            } else {
                Vec::new()
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::TicketStockRequested;

    use super::*;
    use crate::application::usecases::fixtures::{World, inbox, member, system};

    fn usecase(world: &World) -> RepostSurplusTicketsUseCase {
        RepostSurplusTicketsUseCase::new(world.store.clone(), world.aliases())
    }

    async fn ticket(world: &World, external_id: &str, status: StockStatus) -> Ticket {
        let ticket = world
            .import_request(
                crate::application::usecases::ticket::register::RegisterTicketRequest {
                    external_id: external_id.to_string(),
                    ..world.request()
                },
            )
            .await;
        world
            .store
            .update_ticket(ticket.id(), |ticket| match status {
                StockStatus::Rejected => {
                    ticket.record_rejected("insufficient_stock");
                }
                StockStatus::Posted => {
                    ticket.record_posted(Uuid::now_v7(), None);
                }
                _ => {}
            });
        world.store.forget_writes();
        world.store.ticket(ticket.id()).unwrap()
    }

    fn request(
        world: &World,
        ticket_ids: Vec<Uuid>,
        entry: InboxEntry,
    ) -> RepostSurplusTicketsRequest {
        RepostSurplusTicketsRequest {
            harvest_id: world.harvest,
            ticket_ids,
            inbox: entry,
        }
    }

    #[tokio::test]
    async fn reposts_each_rejected_ticket_in_the_closed_harvest() {
        let world = World::new().linked();
        let first = ticket(&world, "1", StockStatus::Rejected).await;
        let second = ticket(&world, "2", StockStatus::Rejected).await;

        let reposted = usecase(&world)
            .handle(
                &system(world.company_id),
                request(
                    &world,
                    vec![first.id(), second.id()],
                    inbox("weighing.HarvestSurplusRecorded"),
                ),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(reposted.len(), 2);
        for id in [first.id(), second.id()] {
            let stored = world.store.ticket(id).unwrap();
            assert_eq!(stored.stock().status(), StockStatus::Requested);
            assert_eq!(stored.stock().rejection(), None);
            assert_eq!(stored.stock().harvest_id(), Some(world.harvest));
        }
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 2);
        assert!(
            requested
                .iter()
                .all(|event| event.harvest_id == Some(world.harvest))
        );
        let actions = world.store.actions();
        assert_eq!(actions.len(), 2);
        assert!(
            actions
                .iter()
                .all(|action| action.action == "weighing.ticket.repost"
                    && action.before.as_ref().unwrap()["stock_status"] == "rejected"
                    && action.after.as_ref().unwrap()["stock_status"] == "requested")
        );
    }

    #[tokio::test]
    async fn a_choice_made_after_the_closing_counted_the_load_gives_way_to_it() {
        let world = World::new().linked();
        let chosen = ticket(&world, "1", StockStatus::Rejected).await;
        world.store.update_ticket(chosen.id(), |ticket| {
            ticket.choose_without_harvest(true).unwrap();
        });
        world.store.forget_writes();

        let reposted = usecase(&world)
            .handle(
                &system(world.company_id),
                request(
                    &world,
                    vec![chosen.id()],
                    inbox("weighing.HarvestSurplusRecorded"),
                ),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(reposted.len(), 1);
        let stored = world.store.ticket(chosen.id()).unwrap();
        assert!(!stored.stock().without_harvest());
        assert_eq!(stored.stock().status(), StockStatus::Requested);
        let requested = world.store.published::<TicketStockRequested>();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].harvest_id, Some(world.harvest));
        assert!(!requested[0].without_harvest);
        let action = &world.store.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["without_harvest"], true);
        assert_eq!(action.after.as_ref().unwrap()["without_harvest"], false);
    }

    #[tokio::test]
    async fn leaves_a_ticket_no_longer_rejected_or_removed_as_it_is() {
        let world = World::new().linked();
        let posted = ticket(&world, "1", StockStatus::Posted).await;
        let removed = ticket(&world, "2", StockStatus::Rejected).await;
        world
            .store
            .update_ticket(removed.id(), |ticket| ticket.remove_for_test());
        world.store.forget_writes();

        let reposted = usecase(&world)
            .handle(
                &system(world.company_id),
                request(
                    &world,
                    vec![posted.id(), removed.id(), Uuid::now_v7()],
                    inbox("weighing.HarvestSurplusRecorded"),
                ),
            )
            .await
            .unwrap()
            .data;

        assert!(reposted.is_empty());
        assert_eq!(
            world.store.ticket(posted.id()).unwrap().stock().status(),
            StockStatus::Posted
        );
        assert_eq!(
            world.store.ticket(removed.id()).unwrap().stock().status(),
            StockStatus::Rejected
        );
        assert!(world.store.published::<TicketStockRequested>().is_empty());
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_load_deleted_at_the_scale_does_not_hold_back_the_others() {
        let world = World::new().linked();
        let deleted = ticket(&world, "1", StockStatus::Rejected).await;
        let kept = ticket(&world, "2", StockStatus::Rejected).await;
        world.detect_removal(deleted.id());
        world.store.forget_writes();

        let reposted = usecase(&world)
            .handle(
                &system(world.company_id),
                request(
                    &world,
                    vec![deleted.id(), kept.id()],
                    inbox("weighing.HarvestSurplusRecorded"),
                ),
            )
            .await
            .unwrap()
            .data;

        let ids: Vec<Uuid> = reposted.iter().map(Ticket::id).collect();
        assert_eq!(ids, [kept.id()]);
    }

    #[tokio::test]
    async fn leaves_a_ticket_rejected_for_another_reason_as_it_is() {
        let world = World::new().linked();
        let other = ticket(&world, "1", StockStatus::Requested).await;
        world.store.update_ticket(other.id(), |ticket| {
            ticket.record_rejected("other_reason");
        });
        world.store.forget_writes();

        let reposted = usecase(&world)
            .handle(
                &system(world.company_id),
                request(
                    &world,
                    vec![other.id()],
                    inbox("weighing.HarvestSurplusRecorded"),
                ),
            )
            .await
            .unwrap()
            .data;

        assert!(reposted.is_empty());
        assert_eq!(
            world.store.ticket(other.id()).unwrap().stock().rejection(),
            Some("other_reason")
        );
        assert!(world.store.published::<TicketStockRequested>().is_empty());
    }

    #[tokio::test]
    async fn never_reposts_a_ticket_of_another_company() {
        let world = World::new().linked();
        let rejected = ticket(&world, "1", StockStatus::Rejected).await;

        let reposted = usecase(&world)
            .handle(
                &system(Uuid::now_v7()),
                request(
                    &world,
                    vec![rejected.id()],
                    inbox("weighing.HarvestSurplusRecorded"),
                ),
            )
            .await
            .unwrap()
            .data;

        assert!(reposted.is_empty());
        assert_eq!(
            world.store.ticket(rejected.id()).unwrap().stock().status(),
            StockStatus::Rejected
        );
    }

    #[tokio::test]
    async fn the_same_event_delivered_twice_reposts_once() {
        let world = World::new().linked();
        let rejected = ticket(&world, "1", StockStatus::Rejected).await;
        let entry = inbox("weighing.HarvestSurplusRecorded");

        for _ in 0..2 {
            usecase(&world)
                .handle(
                    &system(world.company_id),
                    request(&world, vec![rejected.id()], entry),
                )
                .await
                .unwrap();
            world.store.update_ticket(rejected.id(), |ticket| {
                ticket.record_rejected("insufficient_stock");
            });
        }

        assert_eq!(world.store.published::<TicketStockRequested>().len(), 1);
        assert_eq!(world.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_reposts_the_surplus() {
        let world = World::new().linked();
        let rejected = ticket(&world, "1", StockStatus::Rejected).await;

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["ticket:update"]),
                    request(
                        &world,
                        vec![rejected.id()],
                        inbox("weighing.HarvestSurplusRecorded"),
                    ),
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
