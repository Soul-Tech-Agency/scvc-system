use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope, TicketStockReversalRequested};
use shared_kernel::{Actor, Caller, RepositoryError, UseCaseError};

use super::{AliasReaders, TicketAliasMap, review_notice, scale_removal_action, stock_json};
use crate::application::notices::ScaleAutoReversalCapReached;
use crate::application::ports::ticket_link_directory::TicketLinkDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::repositories::traits::ticket_repository::{
    CapNotice, Recorded, TicketKey, TicketRepository,
};
use crate::application::usecases::require_system_caller;
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::entities::ticket::{RemovalChange, Ticket};
use crate::enterprise::value_objects::scale_review::{ReviewReason, ScaleRemovalStatus, daily_cap};
use crate::enterprise::value_objects::ticket_link::blocking;
use crate::enterprise::value_objects::weights::moment;

const BATCH: i64 = 100;
const CAUSE: &str = "scale_removal";

pub struct ResolveScaleRemovalsRequest;

pub struct ResolveScaleRemovalsResponse {
    pub data: Vec<Ticket>,
}

pub struct ResolveScaleRemovalsUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    scales: Arc<dyn ScaleRepository>,
    aliases: AliasReaders,
    links: Arc<dyn TicketLinkDirectory>,
}

struct Resolution {
    change: RemovalChange,
    records: Vec<Recorded>,
    cap_notice: Option<CapNotice>,
}

fn action_name(change: &RemovalChange) -> &'static str {
    match change.after.status() {
        ScaleRemovalStatus::InReview => "weighing.ticket.scale_removal_to_review",
        ScaleRemovalStatus::Reverting => "weighing.ticket.scale_removal_reversal_requested",
        ScaleRemovalStatus::Excluded if change.before.status() == ScaleRemovalStatus::Open => {
            "weighing.ticket.scale_removal_excluded"
        }
        ScaleRemovalStatus::Open
        | ScaleRemovalStatus::Excluded
        | ScaleRemovalStatus::Kept
        | ScaleRemovalStatus::Returned => "weighing.ticket.scale_removal_links_checked",
    }
}

impl ResolveScaleRemovalsUseCase {
    pub fn new(
        ticket_repository: Arc<dyn TicketRepository>,
        scales: Arc<dyn ScaleRepository>,
        aliases: AliasReaders,
        links: Arc<dyn TicketLinkDirectory>,
    ) -> Self {
        Self {
            ticket_repository,
            scales,
            aliases,
            links,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: ResolveScaleRemovalsRequest,
    ) -> Result<ResolveScaleRemovalsResponse, UseCaseError> {
        require_system_caller(caller)?;

        let mut resolved = Vec::new();
        for key in self.ticket_repository.scale_removals_due(BATCH).await? {
            match self.resolve(caller, &key).await {
                Ok(Some(ticket)) => resolved.push(ticket),
                Ok(None) => {}
                Err(error) => tracing::error!(
                    ticket_id = %key.id,
                    company_id = %key.company_id,
                    %error,
                    "the scale removal could not be resolved; it is tried again next run"
                ),
            }
        }
        Ok(ResolveScaleRemovalsResponse { data: resolved })
    }

    async fn resolve(
        &self,
        caller: &Caller,
        key: &TicketKey,
    ) -> Result<Option<Ticket>, UseCaseError> {
        let actor = Actor::system(caller.request_id(), key.company_id);
        let Some(mut ticket) = self
            .ticket_repository
            .find_by_id(key.company_id, key.id)
            .await?
            .filter(Ticket::awaits_scale_resolution)
        else {
            return Ok(None);
        };
        let Some(scale) = self
            .scales
            .find_any(key.company_id, ticket.scale_id())
            .await?
        else {
            return Ok(None);
        };
        let rechecking = ticket
            .pending_scale_removal()
            .is_some_and(|removal| removal.owes_links_recheck());
        if !rechecking && ticket.stock_in_flight() {
            return Ok(None);
        }
        let switched_off = !rechecking && scale.auto_resolve_since().is_none();
        let read = if switched_off {
            Ok(Vec::new())
        } else {
            self.links.links(key.company_id, key.id).await
        };
        let links = match read {
            Ok(links) => blocking(links),
            Err(error) => {
                tracing::warn!(
                    ticket_id = %key.id,
                    company_id = %key.company_id,
                    %error,
                    "the ticket's links could not be read; the episode waits for the next run"
                );
                return Ok(None);
            }
        };
        let aliases = TicketAliasMap::load(&self.aliases, key.company_id, &[&ticket]).await?;
        let now = moment(Utc::now());

        let resolution = if rechecking {
            let Some(change) = ticket.recheck_scale_removal_links(links, now) else {
                return Ok(None);
            };
            Resolution {
                change,
                records: Vec::new(),
                cap_notice: None,
            }
        } else {
            let cap_reached =
                !switched_off && links.is_empty() && self.cap_reached(&scale, now).await?;
            let gate = if switched_off {
                Some(ReviewReason::AutoOff)
            } else {
                cap_reached.then_some(ReviewReason::DailyCap)
            };
            let stock_before = stock_json(&ticket);
            let Some(reversal) = ticket.resolve_scale_removal(links, gate, now)? else {
                return Ok(None);
            };
            let mut records = Vec::new();
            if let Some(movement_id) = reversal.movement_id {
                let mut action =
                    ActionPerformed::new(&actor, "weighing.ticket.revert", "ticket", ticket.id())
                        .before(stock_before)
                        .after(stock_json(&ticket));
                if let Some(after) = action.after.as_mut() {
                    after["cause"] = json!(CAUSE);
                }
                records.push(Recorded {
                    action,
                    events: vec![EventEnvelope::new(
                        &actor,
                        &TicketStockReversalRequested {
                            ticket_id: ticket.id(),
                            company_id: ticket.company_id(),
                            movement_id,
                        },
                    )],
                });
            }
            let cap_notice = (cap_reached && scale.cap_notice_due(now)).then_some(CapNotice {
                scale_id: scale.id(),
                at: now,
            });
            Resolution {
                change: reversal.change,
                records,
                cap_notice,
            }
        };
        self.save(&actor, &scale, ticket, resolution, &aliases, now)
            .await
    }

    async fn cap_reached(&self, scale: &Scale, now: DateTime<Utc>) -> Result<bool, UseCaseError> {
        let volume = self
            .scales
            .auto_reversal_volumes(scale.company_id(), &[scale.id()], now)
            .await?
            .remove(&scale.id())
            .unwrap_or_default();
        Ok(volume.used_last_24h >= daily_cap(volume.tickets, volume.days_with_tickets))
    }

    async fn save(
        &self,
        actor: &Actor,
        scale: &Scale,
        mut ticket: Ticket,
        resolution: Resolution,
        aliases: &TicketAliasMap,
        now: DateTime<Utc>,
    ) -> Result<Option<Ticket>, UseCaseError> {
        let Resolution {
            mut change,
            records,
            cap_notice,
        } = resolution;
        let mut events = Vec::new();
        if ticket.notify_scale_review(now) {
            events.push(review_notice(actor, scale, &ticket));
        }
        if let Some(removal) = ticket.pending_scale_removal() {
            change.after = removal.clone();
        }
        if cap_notice.is_some() && change.after.reasons().contains(&ReviewReason::DailyCap) {
            let volume = self
                .scales
                .auto_reversal_volumes(scale.company_id(), &[scale.id()], now)
                .await?
                .remove(&scale.id())
                .unwrap_or_default();
            events.push(EventEnvelope::new(
                actor,
                &ScaleAutoReversalCapReached {
                    company_id: scale.company_id(),
                    scale_id: scale.id(),
                    scale_name: scale.name().to_string(),
                    daily_cap: daily_cap(volume.tickets, volume.days_with_tickets),
                },
            ));
        }
        let mut all = vec![Recorded {
            action: scale_removal_action(actor, action_name(&change), &ticket, &change, aliases),
            events,
        }];
        all.extend(records);
        match self
            .ticket_repository
            .save_scale_resolution(&ticket, &change.after, &all, cap_notice)
            .await
        {
            Ok(()) => Ok(Some(ticket)),
            Err(RepositoryError::Conflict(_)) => {
                tracing::warn!(
                    ticket_id = %ticket.id(),
                    "ticket changed while its scale removal was resolved; tried again next run"
                );
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use uuid::Uuid;

    use super::*;
    use crate::application::notices::TicketScaleRemovalToReview;
    use crate::application::ports::fakes::ticket_link_directory::FakeTicketLinkDirectory;
    use crate::application::usecases::fixtures::{World, inbox, owner, system, system_caller};
    use crate::application::usecases::ticket::apply_stock_result::{
        ApplyStockResultRequest, ApplyStockResultUseCase, StockResult,
    };
    use crate::enterprise::value_objects::scale_review::{EventActorKind, RemovalOutcome};
    use crate::enterprise::value_objects::stock_status::StockStatus;
    use crate::enterprise::value_objects::ticket_link::{
        TicketLink, TicketLinkDetail, TicketLinkKind,
    };

    struct Bench {
        world: World,
        links: Arc<FakeTicketLinkDirectory>,
    }

    impl Bench {
        fn new() -> Self {
            let bench = Self::switched_off();
            bench
                .world
                .store
                .update_scale(bench.world.scale.id(), |scale| {
                    scale.turn_auto_resolve_on_for_test(Utc::now() - Duration::days(400))
                });
            bench
        }

        fn switched_off() -> Self {
            Self {
                world: World::new().linked(),
                links: Arc::new(FakeTicketLinkDirectory::default()),
            }
        }

        fn usecase(&self) -> ResolveScaleRemovalsUseCase {
            ResolveScaleRemovalsUseCase::new(
                self.world.store.clone(),
                self.world.store.clone(),
                self.world.aliases(),
                self.links.clone(),
            )
        }

        async fn run(&self) -> Vec<Ticket> {
            self.usecase()
                .handle(&system_caller(), ResolveScaleRemovalsRequest)
                .await
                .unwrap()
                .data
        }

        async fn deleted_in(&self, status: StockStatus) -> Ticket {
            let ticket = self.world.ticket_in(status).await;
            self.world.detect_open_removal(ticket.id());
            self.world.store.ticket(ticket.id()).unwrap()
        }

        fn stored(&self, ticket: &Ticket) -> Ticket {
            self.world.store.ticket(ticket.id()).unwrap()
        }

        fn link(&self, ticket: &Ticket, kind: TicketLinkKind, detail: Option<TicketLinkDetail>) {
            self.links.link(
                ticket.company_id(),
                ticket.id(),
                TicketLink {
                    kind,
                    reference: Some("123".to_string()),
                    record_id: Some(Uuid::now_v7()),
                    detail,
                },
            );
        }

        fn actions(&self) -> Vec<String> {
            self.world
                .store
                .actions()
                .into_iter()
                .map(|action| action.action)
                .collect()
        }

        async fn answer_reversed(&self, ticket: &Ticket) {
            ApplyStockResultUseCase::new(
                self.world.store.clone(),
                self.world.aliases(),
                self.world.store.clone(),
            )
            .handle(
                &system(ticket.company_id()),
                ApplyStockResultRequest {
                    ticket_id: ticket.id(),
                    result: StockResult::Reversed,
                    inbox: inbox("weighing.TicketStockReversed"),
                },
            )
            .await
            .unwrap();
        }
    }

    #[tokio::test]
    async fn a_posted_ticket_with_nothing_linked_is_reverted_by_the_system() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Posted).await;
        let movement_id = ticket.stock().movement_id().unwrap();

        let resolved = bench.run().await;

        assert_eq!(resolved.len(), 1);
        let stored = bench.stored(&ticket);
        assert_eq!(stored.stock().status(), StockStatus::ReversalRequested);
        let removal = stored.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::Reverting);
        assert!(removal.automatic());
        assert_eq!(
            removal.events().last().unwrap().actor().kind,
            EventActorKind::System
        );
        assert_eq!(
            bench
                .world
                .store
                .published::<TicketStockReversalRequested>(),
            [TicketStockReversalRequested {
                ticket_id: ticket.id(),
                company_id: ticket.company_id(),
                movement_id,
            }]
        );
        assert_eq!(
            bench.actions(),
            [
                "weighing.ticket.scale_removal_reversal_requested",
                "weighing.ticket.revert"
            ]
        );
        let revert = &bench.world.store.actions()[1];
        assert_eq!(revert.after.as_ref().unwrap()["cause"], "scale_removal");
        assert!(
            bench
                .world
                .store
                .published::<TicketScaleRemovalToReview>()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn a_ticket_out_of_the_stock_is_excluded_without_a_reversal() {
        for (status, outcome) in [
            (StockStatus::Rejected, RemovalOutcome::NotInStock),
            (StockStatus::Reverted, RemovalOutcome::AlreadyReversed),
        ] {
            let bench = Bench::new();
            let ticket = bench.deleted_in(status).await;

            bench.run().await;

            let stored = bench.stored(&ticket);
            assert_eq!(stored.stock().status(), status);
            let removal = stored.pending_scale_removal().unwrap();
            assert_eq!(removal.status(), ScaleRemovalStatus::Excluded);
            assert_eq!(removal.outcome(), outcome);
            assert!(stored.held_by_scale_removal());
            assert!(
                bench
                    .world
                    .store
                    .published::<TicketStockReversalRequested>()
                    .is_empty()
            );
            assert_eq!(bench.actions(), ["weighing.ticket.scale_removal_excluded"]);
        }
    }

    #[tokio::test]
    async fn an_episode_waits_while_the_stock_answer_is_in_flight() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Requested).await;

        assert!(bench.run().await.is_empty());

        assert_eq!(
            bench
                .stored(&ticket)
                .pending_scale_removal()
                .unwrap()
                .status(),
            ScaleRemovalStatus::Open
        );
        assert_eq!(bench.links.calls(), 0);
        assert!(bench.world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_blocking_link_sends_it_to_review_with_the_links_and_tells_the_responsible() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Posted).await;
        bench.link(&ticket, TicketLinkKind::Nfe, None);

        bench.run().await;

        let stored = bench.stored(&ticket);
        assert_eq!(stored.stock().status(), StockStatus::Posted);
        let removal = stored.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert_eq!(removal.reasons(), [ReviewReason::Linked]);
        assert_eq!(removal.links().len(), 1);
        assert_eq!(removal.links()[0].kind, TicketLinkKind::Nfe);
        assert!(
            bench
                .world
                .store
                .published::<TicketStockReversalRequested>()
                .is_empty()
        );
        assert_eq!(
            bench.world.store.published::<TicketScaleRemovalToReview>(),
            [TicketScaleRemovalToReview {
                company_id: ticket.company_id(),
                scale_id: bench.world.scale.id(),
                scale_name: "Balança da matriz".to_string(),
                responsible_user_id: bench.world.scale.responsible_user_id(),
                ticket_id: ticket.id(),
                scale_code: ticket.scale_code().to_string(),
            }]
        );
        assert_eq!(bench.actions(), ["weighing.ticket.scale_removal_to_review"]);
    }

    #[tokio::test]
    async fn a_sale_or_withdrawal_without_contract_fixation_or_title_does_not_block() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Posted).await;
        bench.link(&ticket, TicketLinkKind::Sale, None);
        bench.link(
            &ticket,
            TicketLinkKind::Withdrawal,
            Some(TicketLinkDetail::default()),
        );

        bench.run().await;

        assert_eq!(
            bench
                .stored(&ticket)
                .pending_scale_removal()
                .unwrap()
                .status(),
            ScaleRemovalStatus::Reverting
        );
    }

    #[tokio::test]
    async fn a_failing_link_read_leaves_the_episode_open_for_the_next_run() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Posted).await;
        bench.links.fail_for(ticket.id());

        assert!(bench.run().await.is_empty());

        let stored = bench.stored(&ticket);
        assert_eq!(
            stored.pending_scale_removal().unwrap().status(),
            ScaleRemovalStatus::Open
        );
        assert_eq!(stored.stock().status(), StockStatus::Posted);
        assert!(bench.world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn beyond_the_daily_cap_it_goes_to_review_and_the_owners_are_told_once() {
        let bench = Bench::new();
        let mut tickets = Vec::new();
        for index in 0..5 {
            let mut request = bench.world.request();
            request.external_id = format!("70{index}");
            let ticket = bench.world.import_request(request).await;
            bench.world.store.update_ticket(ticket.id(), |ticket| {
                ticket.record_posted(Uuid::now_v7(), None);
            });
            bench.world.detect_open_removal(ticket.id());
            tickets.push(ticket);
        }

        bench.run().await;

        let statuses: Vec<_> = tickets
            .iter()
            .map(|ticket| {
                bench
                    .stored(ticket)
                    .pending_scale_removal()
                    .unwrap()
                    .status()
            })
            .collect();
        assert_eq!(
            statuses,
            [
                ScaleRemovalStatus::Reverting,
                ScaleRemovalStatus::Reverting,
                ScaleRemovalStatus::Reverting,
                ScaleRemovalStatus::InReview,
                ScaleRemovalStatus::InReview
            ]
        );
        let capped = bench.stored(&tickets[3]);
        assert_eq!(
            capped.pending_scale_removal().unwrap().reasons(),
            [ReviewReason::DailyCap]
        );
        assert_eq!(
            bench.world.store.published::<ScaleAutoReversalCapReached>(),
            [ScaleAutoReversalCapReached {
                company_id: bench.world.company_id,
                scale_id: bench.world.scale.id(),
                scale_name: "Balança da matriz".to_string(),
                daily_cap: 3,
            }]
        );
        assert_eq!(
            bench
                .world
                .store
                .published::<TicketScaleRemovalToReview>()
                .len(),
            2
        );
    }

    #[tokio::test]
    async fn a_link_found_after_the_automatic_reversal_sends_it_back_to_review() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Posted).await;
        bench.run().await;
        bench.answer_reversed(&ticket).await;
        assert_eq!(
            bench
                .stored(&ticket)
                .pending_scale_removal()
                .unwrap()
                .outcome(),
            RemovalOutcome::ReversedBySystem
        );
        bench.link(&ticket, TicketLinkKind::Freight, None);
        bench.world.store.forget_writes();

        bench.run().await;

        let stored = bench.stored(&ticket);
        assert_eq!(stored.stock().status(), StockStatus::Reverted);
        let removal = stored.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert_eq!(removal.reasons(), [ReviewReason::LinkedAfterReversal]);
        assert_eq!(bench.actions(), ["weighing.ticket.scale_removal_to_review"]);
        assert_eq!(
            bench
                .world
                .store
                .published::<TicketScaleRemovalToReview>()
                .len(),
            1
        );
        assert!(bench.run().await.is_empty());
    }

    #[tokio::test]
    async fn a_clean_check_after_the_automatic_reversal_keeps_it_excluded_and_runs_once() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Posted).await;
        bench.run().await;
        bench.answer_reversed(&ticket).await;
        bench.world.store.forget_writes();

        assert_eq!(bench.run().await.len(), 1);
        assert!(bench.run().await.is_empty());

        let removal = bench
            .stored(&ticket)
            .pending_scale_removal()
            .unwrap()
            .clone();
        assert_eq!(removal.status(), ScaleRemovalStatus::Excluded);
        assert_eq!(removal.outcome(), RemovalOutcome::ReversedBySystem);
        assert_eq!(
            bench.actions(),
            ["weighing.ticket.scale_removal_links_checked"]
        );
    }

    #[tokio::test]
    async fn the_responsible_is_told_at_most_once_per_ticket_in_24_hours() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Posted).await;
        bench.world.store.update_ticket(ticket.id(), |ticket| {
            let mut removal = ticket.pending_scale_removal().unwrap().clone();
            removal.mark_notified(Utc::now() - Duration::hours(2));
            ticket.replace_scale_removal_for_test(removal);
        });
        bench.link(&ticket, TicketLinkKind::Title, None);

        bench.run().await;

        assert_eq!(
            bench
                .stored(&ticket)
                .pending_scale_removal()
                .unwrap()
                .status(),
            ScaleRemovalStatus::InReview
        );
        assert!(
            bench
                .world
                .store
                .published::<TicketScaleRemovalToReview>()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn the_links_are_read_in_the_tickets_company_only() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Posted).await;
        bench.links.link(
            Uuid::now_v7(),
            ticket.id(),
            TicketLink {
                kind: TicketLinkKind::Nfe,
                reference: None,
                record_id: None,
                detail: None,
            },
        );

        bench.run().await;

        assert_eq!(
            bench
                .stored(&ticket)
                .pending_scale_removal()
                .unwrap()
                .status(),
            ScaleRemovalStatus::Reverting
        );
    }

    #[tokio::test]
    async fn an_open_episode_of_a_scale_switched_off_since_goes_to_review_as_auto_off() {
        let bench = Bench::switched_off();
        let ticket = bench.deleted_in(StockStatus::Posted).await;

        bench.run().await;

        let stored = bench.stored(&ticket);
        assert_eq!(stored.stock().status(), StockStatus::Posted);
        let removal = stored.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert_eq!(removal.reasons(), [ReviewReason::AutoOff]);
        assert_eq!(bench.links.calls(), 0);
    }

    #[tokio::test]
    async fn a_second_run_changes_nothing_while_the_reversal_is_in_flight() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Posted).await;

        assert_eq!(bench.run().await.len(), 1);
        let actions = bench.actions().len();
        let events = bench.world.store.events().len();

        assert!(bench.run().await.is_empty());

        assert_eq!(bench.actions().len(), actions);
        assert_eq!(bench.world.store.events().len(), events);
        assert_eq!(
            bench
                .stored(&ticket)
                .pending_scale_removal()
                .unwrap()
                .status(),
            ScaleRemovalStatus::Reverting
        );
    }

    #[tokio::test]
    async fn exclusions_without_a_reversal_do_not_use_the_daily_cap() {
        let bench = Bench::new();
        let mut rejected = Vec::new();
        for index in 0..5 {
            let mut request = bench.world.request();
            request.external_id = format!("90{index}");
            let ticket = bench.world.import_request(request).await;
            bench.world.store.update_ticket(ticket.id(), |ticket| {
                if index < 4 {
                    ticket.record_rejected("insufficient_stock");
                } else {
                    ticket.record_posted(Uuid::now_v7(), None);
                }
            });
            bench.world.detect_open_removal(ticket.id());
            rejected.push(ticket);
        }
        let posted = rejected.pop().unwrap();

        bench.run().await;

        for ticket in &rejected {
            assert_eq!(
                bench
                    .stored(ticket)
                    .pending_scale_removal()
                    .unwrap()
                    .status(),
                ScaleRemovalStatus::Excluded
            );
        }
        assert_eq!(
            bench
                .stored(&posted)
                .pending_scale_removal()
                .unwrap()
                .status(),
            ScaleRemovalStatus::Reverting
        );
    }

    #[tokio::test]
    async fn an_episode_in_review_is_never_resolved_by_the_system() {
        let bench = Bench::new();
        let ticket = bench.world.ticket_in(StockStatus::Posted).await;
        bench.world.detect_removal(ticket.id());

        assert!(bench.run().await.is_empty());

        assert_eq!(bench.stored(&ticket).stock().status(), StockStatus::Posted);
        assert!(bench.world.store.events().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_resolves() {
        let bench = Bench::new();

        assert!(matches!(
            bench
                .usecase()
                .handle(
                    owner(bench.world.company_id).caller(),
                    ResolveScaleRemovalsRequest
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
