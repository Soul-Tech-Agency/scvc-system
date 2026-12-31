use std::collections::BTreeMap;
use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::{Actor, Caller, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::repost::reposted;
use super::{AliasReaders, TicketAliasMap};
use crate::application::repositories::traits::ticket_repository::{
    Admission, TicketKey, TicketRepository,
};
use crate::application::usecases::require_system_caller;
use crate::enterprise::entities::ticket::Ticket;

const BATCH: i64 = 100;
const ROLLOUT: &str = "negative_balance_rollout";
const PERIOD_REOPENED: &str = "period_reopened";
/// A run whose tickets fail one after the other for this long gives up: the other quick jobs wait
/// behind it.
pub(super) const GIVE_UP_AFTER: Duration = Duration::from_secs(20);

pub struct RepostDueTicketsRequest;

pub struct RepostDueTicketsResponse {
    pub data: Vec<Ticket>,
    /// The failures the run went on after.
    pub failures: Vec<UseCaseError>,
}

/// What a run did with its tickets. One that keeps failing must not block the others: it is tried
/// again on the next run.
pub(super) struct Run {
    saved: Vec<Ticket>,
    failures: Vec<UseCaseError>,
    first_failed: Option<TicketKey>,
    /// When the first of the failures in a row began.
    failing_since: Option<Instant>,
    give_up_after: Duration,
    pub(super) gave_up: bool,
}

impl Run {
    pub(super) fn new(give_up_after: Duration) -> Self {
        Self {
            saved: Vec::new(),
            failures: Vec::new(),
            first_failed: None,
            failing_since: None,
            give_up_after,
            gave_up: false,
        }
    }

    /// Whether the ticket was saved.
    pub(super) fn record(
        &mut self,
        key: &TicketKey,
        started: Instant,
        result: Result<Option<Ticket>, UseCaseError>,
    ) -> bool {
        match result {
            Ok(ticket) => {
                self.failing_since = None;
                let saved = ticket.is_some();
                self.saved.extend(ticket);
                saved
            }
            Err(error) => {
                self.failed(key, error, started, Instant::now());
                false
            }
        }
    }

    fn failed(&mut self, key: &TicketKey, error: UseCaseError, started: Instant, now: Instant) {
        self.failures.push(error);
        self.first_failed.get_or_insert(*key);
        let since = *self.failing_since.get_or_insert(started);
        self.gave_up = now.duration_since(since) >= self.give_up_after;
    }

    /// The tickets saved and the failures, with one log line for all of them, whatever their number.
    pub(super) fn finish(self, what_failed: &str) -> (Vec<Ticket>, Vec<UseCaseError>) {
        if let (Some(key), Some(error)) = (self.first_failed, self.failures.first()) {
            tracing::error!(
                failed = self.failures.len(),
                gave_up = self.gave_up,
                first_ticket_id = %key.id,
                first_company_id = %key.company_id,
                error = %root_cause(error),
                "{what_failed}; they are tried again next run"
            );
        }
        (self.saved, self.failures)
    }
}

fn response(run: Run) -> RepostDueTicketsResponse {
    let (data, failures) = run.finish("tickets could not be reposted");
    RepostDueTicketsResponse { data, failures }
}

pub(super) fn root_cause(error: &UseCaseError) -> &(dyn Error + 'static) {
    let mut cause: &(dyn Error + 'static) = error;
    while let Some(source) = cause.source() {
        cause = source;
    }
    cause
}

pub struct RepostDueTicketsUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    aliases: AliasReaders,
    give_up_after: Duration,
}

impl RepostDueTicketsUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, aliases: AliasReaders) -> Self {
        Self {
            ticket_repository,
            aliases,
            give_up_after: GIVE_UP_AFTER,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: RepostDueTicketsRequest,
    ) -> Result<RepostDueTicketsResponse, UseCaseError> {
        require_system_caller(caller)?;

        let mut run = Run::new(self.give_up_after);
        for key in self.ticket_repository.repost_due(BATCH).await? {
            if run.gave_up {
                break;
            }
            self.attempt(caller, &key, ROLLOUT, &mut run).await;
        }
        if run.gave_up {
            return Ok(response(run));
        }

        let open = self.reopened().await?;
        let mut left = if open.is_empty() { 0 } else { BATCH };
        let mut after: Option<TicketKey> = None;
        while left > 0 && !run.gave_up {
            let page = self
                .ticket_repository
                .awaiting_months(&open, after.as_ref(), left)
                .await?;
            for key in &page {
                if run.gave_up {
                    break;
                }
                if self.attempt(caller, key, PERIOD_REOPENED, &mut run).await {
                    left -= 1;
                }
            }
            after = page.last().copied();
            if after.is_none() {
                break;
            }
        }

        Ok(response(run))
    }

    /// Whether the ticket was reposted.
    async fn attempt(&self, caller: &Caller, key: &TicketKey, cause: &str, run: &mut Run) -> bool {
        let started = Instant::now();
        let result = self.repost(caller, key, cause).await;
        run.record(key, started, result)
    }

    /// The (company, month) awaited by a ticket that are open again.
    async fn reopened(&self) -> Result<Vec<(Uuid, NaiveDate)>, UseCaseError> {
        let mut awaited: BTreeMap<Uuid, Vec<NaiveDate>> = BTreeMap::new();
        for (company_id, month) in self.ticket_repository.months_awaited().await? {
            awaited.entry(company_id).or_default().push(month);
        }
        let mut open = Vec::new();
        for (company_id, months) in awaited {
            let closed = self
                .aliases
                .closed_months
                .closed(company_id, &months)
                .await?;
            open.extend(
                months
                    .into_iter()
                    .filter(|month| !closed.contains(month))
                    .map(|month| (company_id, month)),
            );
        }
        Ok(open)
    }

    async fn repost(
        &self,
        caller: &Caller,
        key: &TicketKey,
        cause: &str,
    ) -> Result<Option<Ticket>, UseCaseError> {
        let actor = Actor::system(caller.request_id(), key.company_id);
        let ticket = self
            .ticket_repository
            .find_by_id(key.company_id, key.id)
            .await?;
        if cause == PERIOD_REOPENED && !ticket.as_ref().is_some_and(Ticket::awaits_open_month) {
            return Ok(None);
        }
        let Some(ticket) =
            ticket.filter(|ticket| cause == PERIOD_REOPENED || ticket.awaits_rollout_repost())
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
            after["cause"] = json!(cause);
        }
        match self.ticket_repository.save(&ticket, &action, &events).await {
            Ok(held) => Ok(Some(held.unwrap_or(ticket))),
            Err(RepositoryError::Conflict(_)) => {
                tracing::warn!(ticket_id = %ticket.id(), "ticket changed while being reposted by the system");
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::events::TicketStockRequested;
    use shared_kernel::value_objects::PartnerType;
    use shared_kernel::{CallerKind, DomainError};
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{
        World, inbox, integration, moment, nothing_linked, owner, suggested_before, system,
        system_caller,
    };
    use crate::application::usecases::ticket::decide_scale_change::{
        DecideScaleChangeRequest, DecideScaleChangeUseCase, ScaleChangeDecision,
    };
    use crate::application::usecases::ticket::redo::{
        RejectScaleRedoRequest, RejectScaleRedoUseCase,
    };
    use crate::application::usecases::ticket::register::RegisterTicketUseCase;
    use crate::application::usecases::ticket::repost::{RepostTicketRequest, RepostTicketUseCase};
    use crate::application::usecases::ticket::repost_surplus::{
        RepostSurplusTicketsRequest, RepostSurplusTicketsUseCase,
    };
    use crate::application::usecases::ticket::set_scale_removal_reason::{
        SetScaleRemovalReasonRequest, SetScaleRemovalReasonUseCase,
    };
    use crate::application::usecases::ticket::undo_do_not_post::{
        UndoDoNotPostRequest, UndoDoNotPostUseCase,
    };
    use crate::application::usecases::ticket::update::{UpdateTicketRequest, UpdateTicketUseCase};
    use crate::enterprise::entities::participant_alias::ParticipantAlias;
    use crate::enterprise::entities::ticket::TicketLinks;
    use crate::enterprise::value_objects::participant_link::ParticipantLink;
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
        let ticket = rejected(world, external_id, second_weighing_at, "insufficient_stock").await;
        world
            .store
            .update_ticket(ticket.id(), Ticket::mark_repost_due);
        world.store.ticket(ticket.id()).unwrap()
    }

    async fn rejected(
        world: &World,
        external_id: &str,
        second_weighing_at: &str,
        code: &str,
    ) -> Ticket {
        let mut request = world.request();
        request.external_id = external_id.to_string();
        request.second_weighing_at = moment(second_weighing_at);
        request.first_weighing_at = request.second_weighing_at - chrono::Duration::minutes(35);
        let ticket = world.import_request(request).await;
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_rejected(code);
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
                && action.after.as_ref().unwrap()["cause"] == ROLLOUT
                && action.before.as_ref().unwrap()["stock_status"] == "rejected"
        }));
    }

    async fn waiting(world: &World, external_id: &str, second_weighing_at: &str) -> Ticket {
        rejected(world, external_id, second_weighing_at, "period_closed").await
    }

    #[tokio::test]
    async fn the_tickets_of_a_closed_month_enter_by_themselves_once_it_is_reopened() {
        let world = World::new().linked();
        let october = "2026-10-01".parse().unwrap();
        let september = "2026-09-01".parse().unwrap();
        world.closed_months.close(world.company_id, october);
        world.closed_months.close(world.company_id, september);
        let later = waiting(&world, "9001", "2026-10-13T14:55:00-03:00").await;
        let older = waiting(&world, "9002", "2026-10-01T00:00:00-03:00").await;
        let last_of_september = waiting(&world, "9003", "2026-09-30T23:59:00-03:00").await;

        assert!(run(&world).await.is_empty());
        world.closed_months.reopen(world.company_id, october);
        let reposted = run(&world).await;
        let again = run(&world).await;

        assert_eq!(
            reposted.iter().map(Ticket::id).collect::<Vec<_>>(),
            [older.id(), later.id()]
        );
        assert!(again.is_empty());
        assert_eq!(
            world.store.ticket(last_of_september.id()).unwrap(),
            last_of_september
        );
        let actions = world.store.actions();
        assert_eq!(actions.len(), 2);
        assert!(
            actions
                .iter()
                .all(|action| action.after.as_ref().unwrap()["cause"] == PERIOD_REOPENED)
        );
    }

    async fn old_in_review_and_new_waiting(world: &World) -> (Ticket, Ticket) {
        let mut request = world.request();
        request.external_id = "9000".to_string();
        let old = world.import_request(request).await;
        world.store.update_ticket(old.id(), |ticket| {
            ticket.record_posted(Uuid::now_v7(), None);
        });
        world.detect_removal(old.id());
        let new = waiting(world, "9001", "2026-10-13T14:55:00-03:00").await;
        (old, new)
    }

    #[tokio::test]
    async fn the_redo_of_a_ticket_in_review_enters_only_after_a_person_decides_on_the_old_one() {
        for paired in [true, false] {
            let world = World::new().linked();
            let (old, new) = old_in_review_and_new_waiting(&world).await;
            if paired {
                suggested_before(world.store.as_ref(), &old, new.id()).await;
            }

            assert!(run(&world).await.is_empty());
            assert_eq!(world.store.ticket(new.id()).unwrap(), new);

            world.give_removal_reason(old.id(), "test");
            world.store.update_ticket(old.id(), |ticket| {
                ticket
                    .revert_scale_removal(Uuid::now_v7(), Utc::now())
                    .unwrap();
            });
            assert!(run(&world).await.is_empty());

            world.store.update_ticket(old.id(), |ticket| {
                ticket.record_reversed();
                ticket.settle_scale_removal_reversal(None, Utc::now());
            });
            let reposted = run(&world).await;

            assert_eq!(
                reposted.iter().map(Ticket::id).collect::<Vec<_>>(),
                [new.id()]
            );
        }
    }

    #[tokio::test]
    async fn a_ticket_enters_once_a_person_says_it_is_not_the_redo_of_the_old_one() {
        let world = World::new().linked();
        let (old, new) = old_in_review_and_new_waiting(&world).await;
        let pair = suggested_before(world.store.as_ref(), &old, new.id()).await;
        assert!(run(&world).await.is_empty());

        reject_pair(&world, pair).await;
        let reposted = run(&world).await;

        assert_eq!(
            reposted.iter().map(Ticket::id).collect::<Vec<_>>(),
            [new.id()]
        );
    }

    #[tokio::test]
    async fn a_ticket_enters_once_a_person_pairs_the_old_one_by_hand_with_another() {
        let world = World::new().linked();
        let (old, new) = old_in_review_and_new_waiting(&world).await;
        let mut request = world.request();
        request.external_id = "9002".to_string();
        let remade = world.import_request(request).await;
        assert!(run(&world).await.is_empty());

        SetScaleRemovalReasonUseCase::new(world.store.clone(), world.sources())
            .handle(
                &owner(world.company_id),
                SetScaleRemovalReasonRequest {
                    id: old.id(),
                    reason: Some("wrong_weight_redone".to_string()),
                    note: None,
                    redo_ticket_id: Some(remade.id()),
                },
            )
            .await
            .unwrap();
        let reposted = run(&world).await;

        assert_eq!(
            reposted.iter().map(Ticket::id).collect::<Vec<_>>(),
            [new.id()]
        );
    }

    async fn reject_pair(world: &World, id: Uuid) {
        RejectScaleRedoUseCase::new(world.store.clone(), world.sources())
            .handle(&owner(world.company_id), RejectScaleRedoRequest { id })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_person_relaunches_the_redo_only_after_the_old_one_is_reviewed_or_the_pair_undone() {
        for undoes_the_pair in [true, false] {
            let world = World::new().linked();
            let (old, new) = old_in_review_and_new_waiting(&world).await;
            let pair = suggested_before(world.store.as_ref(), &old, new.id()).await;
            let relaunch = || {
                let usecase = RepostTicketUseCase::new(world.store.clone(), world.sources());
                let actor = owner(world.company_id);
                let request = RepostTicketRequest {
                    id: new.id(),
                    harvest_id: None,
                    post_anyway: false,
                    reason: None,
                };
                async move { usecase.handle(&actor, request).await }
            };

            match relaunch().await.map(|response| response.data) {
                Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                    assert_eq!(code, "old_ticket_in_review");
                    assert!(message.contains(&format!("Revise o ticket {}", old.scale_code())));
                }
                other => panic!("expected the old ticket to be named, got {other:?}"),
            }
            assert_eq!(world.store.ticket(new.id()).unwrap(), new);
            assert!(world.store.published::<TicketStockRequested>().is_empty());

            if undoes_the_pair {
                reject_pair(&world, pair).await;
            } else {
                world.give_removal_reason(old.id(), "test");
                world.store.update_ticket(old.id(), |ticket| {
                    ticket
                        .revert_scale_removal(Uuid::now_v7(), Utc::now())
                        .unwrap();
                    ticket.record_reversed();
                    ticket.settle_scale_removal_reversal(None, Utc::now());
                });
            }
            let relaunched = relaunch().await.unwrap().data;

            assert_eq!(relaunched.stock().status(), StockStatus::Requested);
        }
    }

    #[tokio::test]
    async fn undoing_the_do_not_post_of_the_redo_waits_for_the_review_of_the_old_one_too() {
        let world = World::new().linked();
        let (old, new) = old_in_review_and_new_waiting(&world).await;
        let pair = suggested_before(world.store.as_ref(), &old, new.id()).await;
        world.store.update_ticket(new.id(), Ticket::mark_for_test);
        let marked = world.store.ticket(new.id()).unwrap();
        let undo = || {
            let usecase = UndoDoNotPostUseCase::new(world.store.clone(), world.sources());
            let actor = owner(world.company_id);
            let request = UndoDoNotPostRequest {
                id: new.id(),
                reason: "Era outra carga".to_string(),
            };
            async move { usecase.handle(&actor, request).await }
        };

        match undo().await.map(|response| response.data) {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "old_ticket_in_review");
                assert!(message.contains(&format!("Revise o ticket {}", old.scale_code())));
            }
            other => panic!("expected the old ticket to be named, got {other:?}"),
        }
        assert_eq!(world.store.ticket(new.id()).unwrap(), marked);
        assert!(world.store.published::<TicketStockRequested>().is_empty());

        reject_pair(&world, pair).await;
        let sent = undo().await.unwrap().data;

        assert_eq!(sent.stock().status(), StockStatus::Requested);
    }

    #[tokio::test]
    async fn accepting_a_change_of_the_redo_waits_for_the_review_of_the_old_one_too() {
        let world = World::new().linked();
        let (old, new) = old_in_review_and_new_waiting(&world).await;
        let pair = suggested_before(world.store.as_ref(), &old, new.id()).await;
        let links = TicketLinks {
            product_id: Some(world.soybean),
            producer: ParticipantLink::OwnStock,
            ..TicketLinks::default()
        };
        world.store.update_ticket(new.id(), |ticket| {
            ticket.repost(None, &links).unwrap().unwrap();
            ticket.record_posted(Uuid::now_v7(), None);
            ticket.revert().unwrap();
            ticket.record_reversed();
            ticket.repost(None, &links).unwrap().unwrap();
            ticket.record_rejected("period_closed");
        });
        let mut heavier = world.request();
        heavier.external_id = "9001".to_string();
        heavier.second_weighing_at = new.second_weighing_at();
        heavier.first_weighing_at = new.first_weighing_at();
        heavier.gross_weight_kg += 100;
        let held = RegisterTicketUseCase::new(world.store.clone(), world.sources())
            .handle(&integration(world.company_id, &["ticket:create"]), heavier)
            .await;
        assert!(matches!(
            held,
            Err(UseCaseError::Conflict {
                code: "ticket_in_stock",
                ..
            })
        ));
        world.store.update_ticket(new.id(), |ticket| {
            ticket
                .send_scale_change_to_review(&[], Vec::new(), Utc::now())
                .unwrap();
        });
        let id = new.id();
        let accept = || {
            let usecase = DecideScaleChangeUseCase::new(
                world.store.clone(),
                world.sources(),
                nothing_linked(),
                ScaleChangeDecision::Apply,
            );
            let actor = owner(world.company_id);
            async move {
                usecase
                    .handle(
                        &actor,
                        DecideScaleChangeRequest {
                            id,
                            reason: "Conferido no papel".to_string(),
                        },
                    )
                    .await
            }
        };

        assert!(matches!(
            accept().await,
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) if code == "old_ticket_in_review"
        ));

        reject_pair(&world, pair).await;
        let sent = accept().await.unwrap().data;

        assert_eq!(sent.stock().status(), StockStatus::Requested);
    }

    #[tokio::test]
    async fn the_redo_is_not_marked_and_unmarked_as_third_party_while_the_old_one_is_in_review() {
        let world = World::new().linked();
        let (old, new) = old_in_review_and_new_waiting(&world).await;
        let pair = suggested_before(world.store.as_ref(), &old, new.id()).await;
        let correct = |third_party: bool| {
            let usecase = UpdateTicketUseCase::new(world.store.clone(), world.sources());
            let actor = owner(world.company_id);
            let request = UpdateTicketRequest {
                third_party: Some(third_party),
                ..UpdateTicketRequest::new(new.id(), "Pesagem avulsa")
            };
            async move { usecase.handle(&actor, request).await }
        };

        assert!(matches!(
            correct(true).await,
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) if code == "old_ticket_in_review"
        ));
        assert_eq!(world.store.ticket(new.id()).unwrap(), new);

        reject_pair(&world, pair).await;
        correct(true).await.unwrap();
        let sent = correct(false).await.unwrap().data;

        assert_eq!(sent.stock().status(), StockStatus::Requested);
    }

    #[tokio::test]
    async fn the_surplus_of_a_harvest_leaves_the_redo_out_while_the_old_one_is_in_review() {
        let world = World::new().linked();
        let (old, new) = old_in_review_and_new_waiting(&world).await;
        let pair = suggested_before(world.store.as_ref(), &old, new.id()).await;
        let surplus = || {
            let usecase = RepostSurplusTicketsUseCase::new(world.store.clone(), world.aliases());
            let actor = system(world.company_id);
            let request = RepostSurplusTicketsRequest {
                harvest_id: world.harvest,
                ticket_ids: vec![new.id()],
                inbox: inbox("weighing.HarvestSurplusRecorded"),
            };
            async move { usecase.handle(&actor, request).await.unwrap().data }
        };

        assert!(surplus().await.is_empty());
        assert_eq!(world.store.ticket(new.id()).unwrap(), new);

        reject_pair(&world, pair).await;
        assert_eq!(
            surplus().await.iter().map(Ticket::id).collect::<Vec<_>>(),
            [new.id()]
        );
    }

    #[tokio::test]
    async fn another_producers_ticket_does_not_wait_for_the_one_in_review() {
        let world = World::new().linked();
        let mut joao = ParticipantAlias::new(
            world.company_id,
            world.scale.id(),
            PartnerType::Producer,
            "99",
            Some("João"),
        )
        .unwrap();
        joao.relink(ParticipantLink::Partner(world.joao)).unwrap();
        let store = Arc::into_inner(world.store)
            .unwrap()
            .with_participant_alias(joao);
        let world = World {
            store: Arc::new(store),
            ..world
        };
        old_in_review_and_new_waiting(&world).await;
        let mut request = world.request();
        request.external_id = "9002".to_string();
        request.participants[0].external_id = "99".to_string();
        let other = world.import_request(request).await;
        world.store.update_ticket(other.id(), |ticket| {
            ticket.record_rejected("period_closed");
        });

        let reposted = run(&world).await;

        assert_eq!(
            reposted.iter().map(Ticket::id).collect::<Vec<_>>(),
            [other.id()]
        );
    }

    #[tokio::test]
    async fn a_whole_page_of_tickets_that_fail_does_not_hold_the_ones_after_it() {
        let world = World::new().linked();
        let october = "2026-10-01".parse().unwrap();
        world.closed_months.close(world.company_id, october);
        for number in 0..BATCH {
            let failing = waiting(
                &world,
                &format!("{}", 9000 + number),
                "2026-10-13T08:00:00-03:00",
            )
            .await;
            world.store.fail_saves_of(failing.id());
        }
        let first = waiting(&world, "9900", "2026-10-13T09:00:00-03:00").await;
        let second = waiting(&world, "9901", "2026-10-13T09:01:00-03:00").await;
        world.closed_months.reopen(world.company_id, october);

        let reposted = run(&world).await;

        assert_eq!(
            reposted.iter().map(Ticket::id).collect::<Vec<_>>(),
            [first.id(), second.id()]
        );
    }

    #[tokio::test]
    async fn a_run_with_failures_counts_them_and_gives_up_when_they_go_on_for_too_long() {
        let world = World::new().linked();
        for number in 0..3 {
            let failing = waiting(
                &world,
                &format!("{}", 9000 + number),
                "2026-10-13T08:00:00-03:00",
            )
            .await;
            world.store.fail_saves_of(failing.id());
        }
        let last = waiting(&world, "9900", "2026-10-13T09:00:00-03:00").await;
        let run = async |give_up_after: Duration| {
            let mut usecase = usecase(&world);
            usecase.give_up_after = give_up_after;
            usecase
                .handle(&system_caller(), RepostDueTicketsRequest)
                .await
                .unwrap()
        };

        let slow = run(Duration::ZERO).await;
        let quick = run(GIVE_UP_AFTER).await;

        assert_eq!((slow.data.len(), slow.failures.len()), (0, 1));
        assert_eq!(quick.failures.len(), 3);
        assert_eq!(
            quick.data.iter().map(Ticket::id).collect::<Vec<_>>(),
            [last.id()]
        );
        assert_eq!(
            root_cause(&quick.failures[0]).to_string(),
            "the database failed"
        );
    }

    #[test]
    fn only_failures_in_a_row_make_a_run_give_up() {
        let key = TicketKey {
            company_id: Uuid::now_v7(),
            id: Uuid::now_v7(),
            second_weighing_at: moment("2026-10-13T08:00:00-03:00"),
        };
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut run = Run::new(GIVE_UP_AFTER);
        let fail = |run: &mut Run, from: u64, to: u64| {
            run.failed(&key, UseCaseError::NotFound("ticket"), at(from), at(to));
            run.gave_up
        };

        assert!(!fail(&mut run, 0, 10));
        assert!(!fail(&mut run, 10, 19));
        run.failing_since = None;
        assert!(!fail(&mut run, 30, 40));
        assert!(!fail(&mut run, 40, 49));
        assert!(fail(&mut run, 49, 50));
        assert_eq!(run.failures.len(), 5);
    }

    #[tokio::test]
    async fn a_ticket_refused_for_another_reason_or_deleted_at_the_scale_does_not_enter() {
        let world = World::new().linked();
        let refused = flagged(&world, "9001", "2026-10-13T14:55:00-03:00").await;
        world
            .store
            .update_ticket(refused.id(), Ticket::drop_repost_due);
        let deleted = waiting(&world, "9002", "2026-10-14T14:55:00-03:00").await;
        world.detect_open_removal(deleted.id());

        assert!(run(&world).await.is_empty());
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
                    reason: None,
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
        let world = World::new().linked();
        let in_closed = flagged(&world, "9001", "2026-10-01T09:00:00-03:00").await;
        RepostTicketUseCase::new(world.store.clone(), world.sources())
            .handle(
                &owner(world.company_id),
                RepostTicketRequest {
                    id: in_closed.id(),
                    harvest_id: Some(Some(world.harvest)),
                    post_anyway: false,
                    reason: None,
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
