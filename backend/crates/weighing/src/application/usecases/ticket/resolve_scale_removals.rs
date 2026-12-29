use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, ScaleReviewKind, TicketStockReversalRequested,
};
use shared_kernel::{Actor, Caller, RepositoryError, UseCaseError};

use super::{AliasReaders, TicketAliasMap, review_notice, scale_removal_action, stock_json};
use crate::application::ports::ticket_link_directory::TicketLinkDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::repositories::traits::ticket_repository::{
    CapNotice, DueRemoval, Recorded, ReversalCap, TicketKey, TicketRepository,
};
use crate::application::usecases::require_system_caller;
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::entities::ticket::{RemovalChange, Ticket};
use crate::enterprise::value_objects::scale_review::{ReviewReason, ScaleRemovalStatus, daily_cap};
use crate::enterprise::value_objects::ticket_link::blocking;
use crate::enterprise::value_objects::weights::moment;
use shared_kernel::events::ScaleAutoReversalCapReached;

const BATCH: i64 = 100;
const PAGES_PER_RUN: usize = 10;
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
    reversal_cap: Option<ReversalCap>,
    daily_cap: i64,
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
        let mut after: Option<DueRemoval> = None;
        for _ in 0..PAGES_PER_RUN {
            let due = self
                .ticket_repository
                .scale_removals_due(after, BATCH)
                .await?;
            let Some(last) = due.last().copied() else {
                break;
            };
            for removal in &due {
                let key = removal.key;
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
            after = Some(last);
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
        let Some(pending) = ticket.pending_scale_removal() else {
            return Ok(None);
        };
        let rechecking = pending.owes_links_recheck();
        if !rechecking && ticket.stock_in_flight() {
            return Ok(None);
        }
        let switched_off = !rechecking && !scale.auto_reversal_covers(pending.detected_at());
        let read = if switched_off {
            Ok(Vec::new())
        } else {
            self.links.links(key.company_id, key.id).await
        };
        let links = match read {
            Ok(links) => blocking(links, ticket.direction()),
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
                reversal_cap: None,
                daily_cap: 0,
            }
        } else {
            let month_closed =
                ticket.stock().status().holds_movement() && aliases.closed_month(&ticket).is_some();
            let free = !switched_off && !month_closed && links.is_empty();
            let (daily_cap, cap_reached) = if free {
                self.cap(&scale, now).await?
            } else {
                (0, false)
            };
            let gates: Vec<ReviewReason> = [
                (switched_off, ReviewReason::AutoOff),
                (month_closed, ReviewReason::MonthClosed),
                (cap_reached, ReviewReason::DailyCap),
            ]
            .into_iter()
            .filter_map(|(holds, reason)| holds.then_some(reason))
            .collect();
            let stock_before = stock_json(&ticket);
            let Some(reversal) = ticket.resolve_scale_removal(links, &gates, now)? else {
                return Ok(None);
            };
            let mut records = Vec::new();
            let reversal_cap = reversal.movement_id.map(|_| ReversalCap {
                scale_id: scale.id(),
                limit: daily_cap,
                at: now,
            });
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
                            residue_movement_id: None,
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
                reversal_cap,
                daily_cap,
            }
        };
        self.save(&actor, &scale, ticket, resolution, &aliases, now)
            .await
    }

    async fn cap(&self, scale: &Scale, now: DateTime<Utc>) -> Result<(i64, bool), UseCaseError> {
        let volume = self
            .scales
            .auto_reversal_volumes(scale.company_id(), &[scale.id()], now)
            .await?
            .remove(&scale.id())
            .unwrap_or_default();
        let cap = daily_cap(volume.tickets, volume.days_with_tickets);
        Ok((cap, volume.used_last_24h >= cap))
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
            reversal_cap,
            daily_cap,
        } = resolution;
        let mut events = Vec::new();
        if ticket.notify_scale_review(now) {
            events.push(review_notice(
                actor,
                scale,
                &ticket,
                ScaleReviewKind::Removal,
            ));
        }
        if let Some(removal) = ticket.pending_scale_removal() {
            change.after = removal.clone();
        }
        if cap_notice.is_some() && change.after.reasons().contains(&ReviewReason::DailyCap) {
            events.push(EventEnvelope::new(
                actor,
                &ScaleAutoReversalCapReached {
                    company_id: scale.company_id(),
                    scale_id: scale.id(),
                    scale_name: scale.name().to_string(),
                    daily_cap,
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
            .save_scale_resolution(&ticket, &change.after, &all, cap_notice, reversal_cap)
            .await
        {
            Ok(held) => Ok(Some(held.unwrap_or(ticket))),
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
    use crate::application::ports::fakes::ticket_link_directory::FakeTicketLinkDirectory;
    use crate::application::usecases::fixtures::{World, inbox, owner, system, system_caller};
    use crate::application::usecases::ticket::apply_stock_result::{
        ApplyStockResultRequest, ApplyStockResultUseCase, StockResult,
    };
    use crate::enterprise::value_objects::scale_review::{EventActorKind, RemovalOutcome};
    use crate::enterprise::value_objects::stock_status::StockStatus;
    use crate::enterprise::value_objects::ticket_link::{
        TicketLink, TicketLinkDetail, TicketLinkKind, TitleRole,
    };
    use shared_kernel::events::{TicketScaleRemovalToReview, TicketStockReversalRequested};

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
                residue_movement_id: None,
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
                kind: ScaleReviewKind::Removal,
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
    async fn an_incoming_tickets_purchase_fixation_funrural_and_payable_title_do_not_block() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Posted).await;
        assert_eq!(
            ticket.direction(),
            crate::enterprise::value_objects::direction::Direction::Inbound
        );
        let purchase = TicketLinkDetail {
            contract_id: Some(Uuid::now_v7()),
            fixation_ids: vec![Uuid::now_v7()],
            title_id: Some(Uuid::now_v7()),
            title_role: Some(TitleRole::PurchasePayable),
            ..TicketLinkDetail::default()
        };
        bench.link(&ticket, TicketLinkKind::Purchase, Some(purchase.clone()));
        bench.link(&ticket, TicketLinkKind::Title, Some(purchase));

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
    async fn another_title_of_an_incoming_ticket_still_sends_it_to_review() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Posted).await;
        bench.link(
            &ticket,
            TicketLinkKind::Title,
            Some(TicketLinkDetail {
                title_id: Some(Uuid::now_v7()),
                title_role: Some(TitleRole::Other),
                ..TicketLinkDetail::default()
            }),
        );

        bench.run().await;

        let removal = bench
            .stored(&ticket)
            .pending_scale_removal()
            .unwrap()
            .clone();
        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert_eq!(removal.reasons(), [ReviewReason::Linked]);
    }

    #[tokio::test]
    async fn a_switch_turned_off_and_on_again_after_the_detection_still_sends_it_to_review() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Posted).await;
        bench
            .world
            .store
            .update_scale(bench.world.scale.id(), |scale| {
                scale.turn_auto_reversal(false, Uuid::now_v7(), Utc::now());
                scale.turn_auto_reversal(true, Uuid::now_v7(), Utc::now());
            });

        bench.run().await;

        let stored = bench.stored(&ticket);
        assert_eq!(stored.stock().status(), StockStatus::Posted);
        let removal = stored.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert_eq!(removal.reasons(), [ReviewReason::AutoOff]);
        assert_eq!(bench.links.calls(), 0);
    }

    #[tokio::test]
    async fn an_episode_of_a_removed_scale_is_never_reverted_automatically() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Posted).await;
        bench
            .world
            .store
            .update_scale(bench.world.scale.id(), |scale| scale.remove());

        bench.run().await;

        let stored = bench.stored(&ticket);
        assert_eq!(stored.stock().status(), StockStatus::Posted);
        assert_eq!(
            stored.pending_scale_removal().unwrap().reasons(),
            [ReviewReason::AutoOff]
        );
        assert!(
            bench
                .world
                .store
                .published::<TicketStockReversalRequested>()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn a_hundred_episodes_that_keep_failing_never_starve_a_newer_one() {
        let bench = Bench::new();
        for index in 0..101 {
            let mut request = bench.world.request();
            request.external_id = format!("5{index:03}");
            let ticket = bench.world.import_request(request).await;
            bench.world.detect_open_removal(ticket.id());
            bench.links.fail_for(ticket.id());
        }
        let newest = bench.deleted_in(StockStatus::Posted).await;

        bench.run().await;

        assert_eq!(
            bench
                .stored(&newest)
                .pending_scale_removal()
                .unwrap()
                .status(),
            ScaleRemovalStatus::Reverting
        );
    }

    #[tokio::test]
    async fn a_reversal_over_the_cap_at_save_time_is_refused_and_the_episode_stays_open() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Posted).await;
        let mut resolved = ticket.clone();
        resolved
            .resolve_scale_removal(Vec::new(), &[], Utc::now())
            .unwrap();
        let removal = resolved.pending_scale_removal().unwrap().clone();

        let refused = bench
            .world
            .store
            .save_scale_resolution(
                &resolved,
                &removal,
                &[],
                None,
                Some(ReversalCap {
                    scale_id: bench.world.scale.id(),
                    limit: 0,
                    at: Utc::now(),
                }),
            )
            .await;

        assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
        assert_eq!(
            bench
                .stored(&ticket)
                .pending_scale_removal()
                .unwrap()
                .status(),
            ScaleRemovalStatus::Open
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

    fn october() -> chrono::NaiveDate {
        "2026-10-01".parse().unwrap()
    }

    #[tokio::test]
    async fn a_deletion_in_a_closed_month_undoes_nothing_and_goes_to_review() {
        for (bench, reasons) in [
            (Bench::new(), vec![ReviewReason::MonthClosed]),
            (
                Bench::switched_off(),
                vec![ReviewReason::AutoOff, ReviewReason::MonthClosed],
            ),
        ] {
            let ticket = bench.deleted_in(StockStatus::Posted).await;
            bench
                .world
                .closed_months
                .close(bench.world.company_id, october());

            bench.run().await;
            bench
                .world
                .closed_months
                .reopen(bench.world.company_id, october());
            assert!(bench.run().await.is_empty());

            let stored = bench.stored(&ticket);
            assert_eq!(stored.stock().status(), StockStatus::Posted);
            assert_eq!(stored.pending_scale_removal().unwrap().reasons(), reasons);
            assert!(
                bench
                    .world
                    .store
                    .published::<TicketStockReversalRequested>()
                    .is_empty()
            );
        }
    }

    #[tokio::test]
    async fn a_deleted_ticket_out_of_the_stock_is_excluded_in_a_closed_month_too() {
        let bench = Bench::new();
        let ticket = bench.deleted_in(StockStatus::Rejected).await;
        bench
            .world
            .closed_months
            .close(bench.world.company_id, october());

        bench.run().await;

        let stored = bench.stored(&ticket);
        assert_eq!(
            stored.scale_removals().last().unwrap().status(),
            ScaleRemovalStatus::Excluded
        );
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
