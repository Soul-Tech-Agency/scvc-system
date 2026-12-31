use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, ScaleReviewKind};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{
    SCALE_REMOVAL_PERSONAL_FIELDS, TicketAliasMap, TicketSources, review_notice, scale_removal_json,
};
use crate::application::repositories::traits::ticket_repository::{
    PresenceVerdict, TicketRepository,
};
use crate::application::usecases::require_scale_sender;
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::entities::ticket::{PresenceStep, Ticket};
use crate::enterprise::value_objects::presence::PresenceReport;
use crate::enterprise::value_objects::scale_review::ReviewGates;
use crate::enterprise::value_objects::text::EXTERNAL_ID;
use crate::enterprise::value_objects::weights::moment;

const REMOVED_IN_THE_SYSTEM: &str =
    "Este ticket foi removido do sistema e não pode ser recebido de novo.";
const TICKET_NOT_FOUND: &str = "ticket_not_found";
const EPISODE_LIMIT: &str =
    "Este ticket mudou muitas vezes na balança hoje. Tente novamente mais tarde.";

pub struct ReportScalePresenceRequest {
    pub scale_id: Uuid,
    pub external_id: String,
    pub present: Option<bool>,
    pub observed_at: Option<String>,
    pub removed_at_scale_at: Option<String>,
    pub backlog: bool,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceAnswer {
    Accepted,
    TicketNotFound,
}

pub struct ReportScalePresenceResponse {
    pub answer: PresenceAnswer,
}

pub struct ReportScalePresenceUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

fn removed_in_the_system() -> UseCaseError {
    UseCaseError::Conflict {
        code: "ticket_conflict",
        message: REMOVED_IN_THE_SYSTEM.to_string(),
    }
}

struct Done {
    outcome: &'static str,
    ticket_id: Option<Uuid>,
    clamped: bool,
}

impl Done {
    fn new(outcome: &'static str, ticket_id: Option<Uuid>, clamped: bool) -> Self {
        Self {
            outcome,
            ticket_id,
            clamped,
        }
    }
}

struct Failed {
    outcome: &'static str,
    ticket_id: Option<Uuid>,
    error: UseCaseError,
}

impl Failed {
    fn new(outcome: &'static str, ticket_id: Option<Uuid>, error: UseCaseError) -> Self {
        Self {
            outcome,
            ticket_id,
            error,
        }
    }
}

fn verdict(
    actor: &Actor,
    scale: &Scale,
    ticket: &Ticket,
    step: PresenceStep,
    aliases: &TicketAliasMap,
) -> PresenceVerdict {
    let record = |name: &str| {
        ActionPerformed::new(actor, name, "ticket", ticket.id())
            .subject_ids(aliases.partner_ids(ticket))
    };
    let mut events = Vec::new();
    let action = match &step {
        PresenceStep::Opened { removal, .. } => {
            if removal.notified_at().is_some() {
                events.push(review_notice(
                    actor,
                    scale,
                    ticket,
                    ScaleReviewKind::Removal,
                ));
            }
            Some(
                record("weighing.ticket.scale_removal_detected")
                    .after(scale_removal_json(removal))
                    .personal_fields(SCALE_REMOVAL_PERSONAL_FIELDS),
            )
        }
        PresenceStep::Returned { before, after, .. } => {
            if after.notified_at() != before.notified_at() {
                events.push(review_notice(
                    actor,
                    scale,
                    ticket,
                    ScaleReviewKind::Removal,
                ));
            }
            Some(
                record("weighing.ticket.scale_return_detected")
                    .before(scale_removal_json(before))
                    .after(scale_removal_json(after))
                    .personal_fields(SCALE_REMOVAL_PERSONAL_FIELDS),
            )
        }
        PresenceStep::DeletedAgain { before, after, .. } => Some(
            record("weighing.ticket.scale_removal_detected")
                .before(scale_removal_json(before))
                .after(scale_removal_json(after))
                .personal_fields(SCALE_REMOVAL_PERSONAL_FIELDS),
        ),
        PresenceStep::Ignored | PresenceStep::Limited | PresenceStep::Moved { .. } => None,
    };
    PresenceVerdict {
        step,
        action,
        events,
    }
}

impl ReportScalePresenceUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReportScalePresenceRequest,
    ) -> Result<ReportScalePresenceResponse, UseCaseError> {
        require_scale_sender(actor)?;
        let company_id = actor.company_id();
        let scale_id = request.scale_id;

        let external_id = EXTERNAL_ID.required(&request.external_id)?;
        let scale = self
            .sources
            .scales
            .find_by_id(company_id, scale_id)
            .await?
            .ok_or(UseCaseError::NotFound("scale"))?;

        let result = self.report(actor, &scale, &external_id, &request).await;
        let (outcome, ticket_id, clamped) = match &result {
            Ok(done) => (done.outcome, done.ticket_id, done.clamped),
            Err(failed) => (failed.outcome, failed.ticket_id, false),
        };
        tracing::info!(
            company_id = %company_id,
            scale_id = %scale_id,
            ticket_id = ticket_id.map(|id| id.to_string()).unwrap_or_default(),
            outcome,
            clamped,
            "scale presence report"
        );
        match result {
            Ok(done) if done.outcome == TICKET_NOT_FOUND => Ok(ReportScalePresenceResponse {
                answer: PresenceAnswer::TicketNotFound,
            }),
            Ok(_) => Ok(ReportScalePresenceResponse {
                answer: PresenceAnswer::Accepted,
            }),
            Err(failed) => Err(failed.error),
        }
    }

    async fn report(
        &self,
        actor: &Actor,
        scale: &Scale,
        external_id: &str,
        request: &ReportScalePresenceRequest,
    ) -> Result<Done, Failed> {
        let now = moment(Utc::now());
        let report = PresenceReport::new(
            request.present,
            request.observed_at.as_deref(),
            request.removed_at_scale_at.as_deref(),
            request.backlog,
        )
        .and_then(|report| report.with_source(request.source.as_deref()))
        .map_err(|error| Failed::new("refused_invalid", None, error.into()))?;
        let settled = report.settle(now).map_err(|error| {
            let outcome = match &error {
                DomainError::Rule { .. } => "refused_clock_skew",
                DomainError::Invalid { .. } => "refused_invalid",
            };
            Failed::new(outcome, None, error.into())
        })?;
        let clamped = settled.clamped(&report);

        let ticket = self
            .ticket_repository
            .find_by_external_id(actor.company_id(), scale.id(), external_id)
            .await
            .map_err(|error| Failed::new("failed", None, error.into()))?;
        let Some(ticket) = ticket else {
            return Ok(Done::new(TICKET_NOT_FOUND, None, clamped));
        };
        let ticket_id = Some(ticket.id());
        if ticket.is_removed() {
            return Err(Failed::new(
                "refused_removed",
                ticket_id,
                removed_in_the_system(),
            ));
        }
        settled
            .check_floor(ticket.created_at())
            .map_err(|error| Failed::new("refused_floor", ticket_id, error.into()))?;

        let aliases = TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket])
            .await
            .map_err(|error| Failed::new("failed", ticket_id, error))?;
        let gates: ReviewGates = scale.review_gates();
        let decide = |ticket: &Ticket| -> Result<PresenceVerdict, UseCaseError> {
            if ticket.is_removed() {
                return Err(removed_in_the_system());
            }
            let step = ticket.report_presence(&settled, &gates, now)?;
            if step == PresenceStep::Limited {
                return Err(UseCaseError::RateLimited {
                    code: "scale_removal_limit",
                    message: EPISODE_LIMIT.to_string(),
                });
            }
            Ok(verdict(actor, scale, ticket, step, &aliases))
        };
        let verdict = self
            .ticket_repository
            .report_presence(actor.company_id(), scale.id(), external_id, &decide)
            .await
            .map_err(|error| {
                let outcome = match &error {
                    UseCaseError::RateLimited { .. } => "limited_episodes",
                    UseCaseError::Conflict { .. } => "refused_removed",
                    UseCaseError::Domain(_) => "refused_floor",
                    _ => "failed",
                };
                Failed::new(outcome, ticket_id, error)
            })?;
        let Some(verdict) = verdict else {
            return Ok(Done::new(TICKET_NOT_FOUND, ticket_id, clamped));
        };
        let outcome = match &verdict.step {
            PresenceStep::Ignored => "ignored_order",
            PresenceStep::Limited => "limited_episodes",
            PresenceStep::Moved {
                kept_noop: true, ..
            } => "kept_noop",
            PresenceStep::Moved { .. } => "moved",
            PresenceStep::Opened { .. } => "opened",
            PresenceStep::Returned { .. } => "returned",
            PresenceStep::DeletedAgain { .. } => "deleted_again",
        };
        Ok(Done::new(outcome, ticket_id, clamped))
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::usecases::fixtures::{World, integration, member, owner};
    use crate::application::usecases::ticket::decide_manual::APPROVE_MANUAL_PERMISSION;
    use crate::enterprise::value_objects::deletion_reason::DeletionReason;
    use crate::enterprise::value_objects::scale_review::{
        RemovalOutcome, ReviewReason, ScaleRemovalStatus,
    };
    use crate::enterprise::value_objects::stock_status::StockStatus;
    use shared_kernel::events::TicketScaleRemovalToReview;

    fn usecase(world: &World) -> ReportScalePresenceUseCase {
        ReportScalePresenceUseCase::new(world.store.clone(), world.sources())
    }

    fn key(world: &World) -> Actor {
        integration(world.company_id, &["ticket:create"])
    }

    fn request(world: &World, present: bool, seconds_ago: i64) -> ReportScalePresenceRequest {
        ReportScalePresenceRequest {
            scale_id: world.scale.id(),
            external_id: "9001".to_string(),
            present: Some(present),
            observed_at: Some((Utc::now() - Duration::seconds(seconds_ago)).to_rfc3339()),
            removed_at_scale_at: None,
            backlog: false,
            source: None,
        }
    }

    async fn send(
        world: &World,
        present: bool,
        seconds_ago: i64,
    ) -> Result<PresenceAnswer, UseCaseError> {
        usecase(world)
            .handle(&key(world), request(world, present, seconds_ago))
            .await
            .map(|response| response.answer)
    }

    async fn imported() -> (World, Uuid) {
        let world = World::new();
        let ticket = world.import(&owner(world.company_id)).await;
        world.store.forget_writes();
        (world, ticket.id())
    }

    fn pending(world: &World, id: Uuid) -> Option<ScaleRemovalStatus> {
        world
            .store
            .ticket(id)
            .unwrap()
            .pending_scale_removal()
            .map(|removal| removal.status())
    }

    fn actions(world: &World) -> Vec<String> {
        world
            .store
            .actions()
            .into_iter()
            .map(|action| action.action)
            .collect()
    }

    #[tokio::test]
    async fn an_absent_ticket_goes_to_review_once_with_its_audit_and_one_message() {
        let (world, id) = imported().await;

        assert_eq!(
            send(&world, false, 30).await.unwrap(),
            PresenceAnswer::Accepted
        );

        let ticket = world.store.ticket(id).unwrap();
        let removal = ticket.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert_eq!(
            removal.reasons(),
            [ReviewReason::AutoOff, ReviewReason::Backlog]
        );
        assert!(removal.reason().is_none());
        assert_eq!(ticket.version(), 1);
        assert!(ticket.last_presence_observed_at().is_some());
        assert!(removal.notified_at().is_some());
        assert_eq!(
            world.store.published::<TicketScaleRemovalToReview>(),
            [TicketScaleRemovalToReview {
                company_id: world.company_id,
                scale_id: world.scale.id(),
                scale_name: "Balança da matriz".to_string(),
                responsible_user_id: world.scale.responsible_user_id(),
                ticket_id: id,
                scale_code: ticket.scale_code().to_string(),
                kind: ScaleReviewKind::Removal,
            }]
        );
        assert_eq!(world.store.events().len(), 1);
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "weighing.ticket.scale_removal_detected");
        assert_eq!(actions[0].after.as_ref().unwrap()["status"], "in_review");
        assert!(matches!(actions[0].actor, CallerKind::Integration(_)));
        assert_eq!(actions[0].personal_fields, ["/reason_note"]);
    }

    fn automatic_mode_on(world: &World, id: Uuid) {
        let weighed = world.store.ticket(id).unwrap().second_weighing_at();
        world.store.update_scale(world.scale.id(), |scale| {
            scale.accept_first_presence_for_test(Utc::now() - Duration::hours(25));
            scale.turn_auto_resolve_on_for_test(weighed.min(Utc::now()) - Duration::hours(1));
        });
    }

    #[tokio::test]
    async fn a_notice_goes_to_review_even_with_the_old_setting_on() {
        let (world, id) = imported().await;
        automatic_mode_on(&world, id);

        send(&world, false, 30).await.unwrap();

        let removal = world
            .store
            .ticket(id)
            .unwrap()
            .pending_scale_removal()
            .cloned()
            .unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert_eq!(removal.reasons(), [ReviewReason::AutoOff]);
        assert_eq!(
            world.store.published::<TicketScaleRemovalToReview>().len(),
            1
        );
    }

    #[tokio::test]
    async fn the_responsible_is_told_once_per_ticket_in_24_hours() {
        let (world, id) = imported().await;

        send(&world, false, 50).await.unwrap();
        send(&world, true, 40).await.unwrap();
        send(&world, false, 30).await.unwrap();

        assert_eq!(world.store.ticket(id).unwrap().scale_removals().len(), 2);
        assert_eq!(
            world.store.published::<TicketScaleRemovalToReview>().len(),
            1
        );
    }

    async fn reversed_then_deleted(automatic: bool) -> (World, Uuid) {
        let world = World::new().linked();
        let ticket = world.ticket_in(StockStatus::Posted).await;
        let id = ticket.id();
        if automatic {
            world.detect_open_removal(id);
            world.store.update_ticket(id, |ticket| {
                ticket
                    .resolve_scale_removal(Vec::new(), &[], Utc::now())
                    .unwrap();
            });
        } else {
            world.detect_removal(id);
            world.store.update_ticket(id, |ticket| {
                ticket
                    .set_scale_removal_reason(
                        DeletionReason::chosen("test", None).unwrap(),
                        Uuid::now_v7(),
                        Utc::now(),
                    )
                    .unwrap();
                ticket
                    .revert_scale_removal(Uuid::now_v7(), Utc::now())
                    .unwrap();
            });
        }
        world.store.update_ticket(id, |ticket| {
            ticket.record_reversed();
            ticket.settle_scale_removal_reversal(None, Utc::now());
        });
        world.store.forget_writes();
        (world, id)
    }

    #[tokio::test]
    async fn a_ticket_reversed_by_the_system_that_comes_back_waits_for_a_person_in_review() {
        let (world, id) = reversed_then_deleted(true).await;
        let version = world.store.ticket(id).unwrap().version();

        send(&world, true, 5).await.unwrap();

        let ticket = world.store.ticket(id).unwrap();
        assert_eq!(ticket.stock().status(), StockStatus::Reverted);
        assert_eq!(ticket.version(), version + 1);
        let removal = ticket.pending_scale_removal().unwrap();
        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert_eq!(removal.reasons(), [ReviewReason::AutoOff]);
        assert!(removal.is_back_in_review());
        assert_eq!(
            world.store.published::<TicketScaleRemovalToReview>().len(),
            1
        );
        assert_eq!(world.store.events().len(), 1);
        assert_eq!(actions(&world), ["weighing.ticket.scale_return_detected"]);

        send(&world, true, 2).await.unwrap();

        assert_eq!(actions(&world), ["weighing.ticket.scale_return_detected"]);
        assert_eq!(pending(&world, id), Some(ScaleRemovalStatus::InReview));
    }

    #[tokio::test]
    async fn a_new_deletion_after_the_return_is_recorded_once_without_another_message() {
        let (world, id) = reversed_then_deleted(true).await;
        send(&world, true, 15).await.unwrap();
        let version = world.store.ticket(id).unwrap().version();
        world.store.forget_writes();

        send(&world, false, 10).await.unwrap();
        send(&world, false, 5).await.unwrap();

        let ticket = world.store.ticket(id).unwrap();
        let removal = ticket.pending_scale_removal().unwrap();
        assert!(!removal.is_back_in_review());
        assert_eq!(removal.status(), ScaleRemovalStatus::InReview);
        assert_eq!(ticket.scale_removals().len(), 1);
        assert_eq!(ticket.version(), version + 1);
        assert_eq!(actions(&world), ["weighing.ticket.scale_removal_detected"]);
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_review_after_the_automatic_reversal_stays_open_when_the_ticket_comes_back() {
        let (world, id) = reversed_then_deleted(true).await;
        world.store.update_ticket(id, |ticket| {
            ticket.recheck_scale_removal_links(
                vec![crate::enterprise::value_objects::ticket_link::TicketLink {
                    kind: crate::enterprise::value_objects::ticket_link::TicketLinkKind::Freight,
                    reference: None,
                    record_id: None,
                    detail: None,
                    allocated: false,
                }],
                Utc::now(),
            );
        });
        assert_eq!(pending(&world, id), Some(ScaleRemovalStatus::InReview));

        send(&world, true, 5).await.unwrap();

        let ticket = world.store.ticket(id).unwrap();
        assert_eq!(ticket.stock().status(), StockStatus::Reverted);
        assert_eq!(pending(&world, id), Some(ScaleRemovalStatus::InReview));
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn a_ticket_reversed_by_a_person_that_comes_back_waits_for_a_person() {
        let (world, id) = reversed_then_deleted(false).await;

        send(&world, true, 5).await.unwrap();

        let ticket = world.store.ticket(id).unwrap();
        assert_eq!(ticket.stock().status(), StockStatus::Reverted);
        assert_eq!(
            ticket.latest_scale_removal().unwrap().outcome(),
            RemovalOutcome::Returned
        );
        assert!(world.store.events().is_empty());
        assert_eq!(actions(&world), ["weighing.ticket.scale_return_detected"]);
    }

    #[tokio::test]
    async fn a_reconciliation_notice_keeps_its_origin() {
        let (world, id) = imported().await;

        usecase(&world)
            .handle(
                &key(&world),
                ReportScalePresenceRequest {
                    source: Some("reconciliation".to_string()),
                    ..request(&world, false, 30)
                },
            )
            .await
            .unwrap();

        assert_eq!(
            world
                .store
                .ticket(id)
                .unwrap()
                .pending_scale_removal()
                .unwrap()
                .origin(),
            crate::enterprise::value_objects::scale_review::RemovalOrigin::Reconciliation
        );
    }

    #[tokio::test]
    async fn the_first_accepted_report_stamps_the_scales_first_day_once() {
        let (world, _) = imported().await;

        send(&world, false, 30).await.unwrap();
        let first = world
            .store
            .scale(world.scale.id())
            .unwrap()
            .presence_first_accepted_at();
        send(&world, true, 20).await.unwrap();

        assert!(first.is_some());
        assert_eq!(
            world
                .store
                .scale(world.scale.id())
                .unwrap()
                .presence_first_accepted_at(),
            first
        );
    }

    #[tokio::test]
    async fn after_the_first_day_with_automatic_mode_off_the_review_reason_is_auto_off_only() {
        let (world, id) = imported().await;
        world.store.update_scale(world.scale.id(), |scale| {
            scale.accept_first_presence_for_test(Utc::now() - Duration::hours(25))
        });

        send(&world, false, 30).await.unwrap();

        assert_eq!(
            world
                .store
                .ticket(id)
                .unwrap()
                .pending_scale_removal()
                .unwrap()
                .reasons(),
            [ReviewReason::AutoOff]
        );
    }

    #[tokio::test]
    async fn the_apps_backlog_mark_sends_the_notice_to_review_as_backlog() {
        let (world, id) = imported().await;
        world.store.update_scale(world.scale.id(), |scale| {
            scale.accept_first_presence_for_test(Utc::now() - Duration::hours(25))
        });

        usecase(&world)
            .handle(
                &key(&world),
                ReportScalePresenceRequest {
                    backlog: true,
                    ..request(&world, false, 30)
                },
            )
            .await
            .unwrap();

        assert_eq!(
            world
                .store
                .ticket(id)
                .unwrap()
                .pending_scale_removal()
                .unwrap()
                .reasons(),
            [ReviewReason::AutoOff, ReviewReason::Backlog]
        );
    }

    #[tokio::test]
    async fn a_repeat_or_an_older_or_equal_report_changes_and_writes_nothing() {
        let (world, id) = imported().await;
        let observed = (Utc::now() - Duration::seconds(30)).to_rfc3339();
        let at = |present| ReportScalePresenceRequest {
            observed_at: Some(observed.clone()),
            ..request(&world, present, 0)
        };
        usecase(&world)
            .handle(&key(&world), at(false))
            .await
            .unwrap();
        world.store.forget_writes();

        for report in [at(false), at(true), request(&world, true, 60)] {
            usecase(&world).handle(&key(&world), report).await.unwrap();
        }

        assert_eq!(pending(&world, id), Some(ScaleRemovalStatus::InReview));
        assert!(world.store.actions().is_empty());
        assert_eq!(world.store.ticket(id).unwrap().scale_removals().len(), 1);
    }

    #[tokio::test]
    async fn coming_back_closes_the_episode_and_a_later_delete_opens_a_new_one() {
        let (world, id) = imported().await;

        send(&world, false, 40).await.unwrap();
        send(&world, true, 30).await.unwrap();
        assert_eq!(pending(&world, id), None);
        send(&world, false, 20).await.unwrap();

        let ticket = world.store.ticket(id).unwrap();
        assert_eq!(ticket.scale_removals().len(), 2);
        assert_eq!(
            ticket.scale_removals()[0].status(),
            ScaleRemovalStatus::Returned
        );
        assert_eq!(pending(&world, id), Some(ScaleRemovalStatus::InReview));
        assert_eq!(
            actions(&world),
            [
                "weighing.ticket.scale_removal_detected",
                "weighing.ticket.scale_return_detected",
                "weighing.ticket.scale_removal_detected"
            ]
        );
    }

    #[tokio::test]
    async fn a_kept_ticket_ignores_further_absence_and_a_return_lets_a_new_delete_open_again() {
        let (world, id) = imported().await;
        send(&world, false, 50).await.unwrap();
        world.store.update_ticket(id, |ticket| {
            let user = Uuid::now_v7();
            ticket
                .set_scale_removal_reason(
                    DeletionReason::chosen("test", None).unwrap(),
                    user,
                    Utc::now(),
                )
                .unwrap();
            ticket.keep_scale_removal(user, Utc::now()).unwrap();
        });
        world.store.forget_writes();

        send(&world, false, 40).await.unwrap();
        assert_eq!(pending(&world, id), Some(ScaleRemovalStatus::Kept));
        assert!(world.store.actions().is_empty());

        send(&world, true, 30).await.unwrap();
        assert_eq!(pending(&world, id), None);
        send(&world, false, 20).await.unwrap();
        assert_eq!(pending(&world, id), Some(ScaleRemovalStatus::InReview));
    }

    #[tokio::test]
    async fn a_report_never_touches_the_ticket_data_and_bumps_the_version_only_when_it_opens() {
        let (world, id) = imported().await;
        let before = world.store.ticket(id).unwrap();

        send(&world, false, 30).await.unwrap();
        send(&world, true, 20).await.unwrap();

        let after = world.store.ticket(id).unwrap();
        assert_eq!(after.version(), before.version() + 1);
        assert_eq!(after.stock(), before.stock());
        assert_eq!(after.corrections(), before.corrections());
        assert_eq!(
            after.last_sent_fingerprint(),
            before.last_sent_fingerprint()
        );
    }

    #[tokio::test]
    async fn the_sixth_episode_in_a_day_is_refused_and_the_mark_does_not_move() {
        let (world, id) = imported().await;
        for index in 0..5 {
            send(&world, false, 200 - index * 40).await.unwrap();
            send(&world, true, 180 - index * 40).await.unwrap();
        }
        let mark = world.store.ticket(id).unwrap().last_presence_observed_at();
        world.store.forget_writes();

        let refused = send(&world, false, 5).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::RateLimited {
                code: "scale_removal_limit",
                ..
            })
        ));
        let ticket = world.store.ticket(id).unwrap();
        assert_eq!(ticket.last_presence_observed_at(), mark);
        assert_eq!(ticket.scale_removals().len(), 5);
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn the_limit_counts_by_the_server_clock_and_frees_after_a_day() {
        let (world, id) = imported().await;
        for index in 0..5 {
            send(&world, false, 200 - index * 40).await.unwrap();
            send(&world, true, 180 - index * 40).await.unwrap();
        }
        world.store.update_ticket(id, |ticket| {
            ticket.age_removals_for_test(Duration::hours(25))
        });

        assert!(send(&world, false, 5).await.is_ok());
    }

    #[tokio::test]
    async fn a_ticket_removed_in_the_system_conflicts_and_opens_nothing() {
        let (world, id) = imported().await;
        world
            .store
            .update_ticket(id, |ticket| ticket.remove_for_test());

        assert!(matches!(
            send(&world, false, 30).await,
            Err(UseCaseError::Conflict {
                code: "ticket_conflict",
                ..
            })
        ));
        assert!(world.store.ticket(id).unwrap().scale_removals().is_empty());
    }

    #[tokio::test]
    async fn an_unknown_ticket_is_told_apart_from_an_unknown_scale() {
        let (world, _) = imported().await;
        let mut other = request(&world, false, 30);
        other.external_id = "nope".to_string();

        assert_eq!(
            usecase(&world)
                .handle(&key(&world), other)
                .await
                .unwrap()
                .answer,
            PresenceAnswer::TicketNotFound
        );
    }

    #[tokio::test]
    async fn another_companys_removed_or_missing_scale_answers_the_same_not_found() {
        let (world, _) = imported().await;
        let stranger = integration(Uuid::now_v7(), &["ticket:create"]);
        let other_company = usecase(&world)
            .handle(&stranger, request(&world, false, 30))
            .await;
        let missing = usecase(&world)
            .handle(
                &key(&world),
                ReportScalePresenceRequest {
                    scale_id: Uuid::now_v7(),
                    ..request(&world, false, 30)
                },
            )
            .await;
        world
            .store
            .update_scale(world.scale.id(), |scale| scale.remove());
        let removed = usecase(&world)
            .handle(&key(&world), request(&world, false, 30))
            .await;

        for result in [removed, other_company, missing] {
            assert!(matches!(result, Err(UseCaseError::NotFound("scale"))));
        }
    }

    #[tokio::test]
    async fn only_the_owner_or_ticket_create_may_report() {
        let (world, id) = imported().await;
        let report = || request(&world, false, 30);

        assert!(matches!(
            usecase(&world)
                .handle(&member(world.company_id, &["ticket:read"]), report())
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&integration(world.company_id, &["ticket:update"]), report())
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(
            usecase(&world)
                .handle(&owner(world.company_id), report())
                .await
                .is_ok()
        );
        assert_eq!(pending(&world, id), Some(ScaleRemovalStatus::InReview));
    }

    #[tokio::test]
    async fn a_person_sends_the_scale_s_notice_only_with_the_approver_s_permission() {
        let (world, id) = imported().await;
        let clerk = member(
            world.company_id,
            &["ticket:create", "ticket:read", "ticket:update"],
        );
        let approver = member(
            world.company_id,
            &["ticket:create", APPROVE_MANUAL_PERMISSION],
        );

        let deleted = usecase(&world)
            .handle(&clerk, request(&world, false, 50))
            .await;
        assert_eq!(pending(&world, id), None);
        send(&world, false, 40).await.unwrap();
        let back = usecase(&world)
            .handle(&clerk, request(&world, true, 30))
            .await;

        for refused in [deleted, back] {
            assert!(matches!(
                refused,
                Err(UseCaseError::Forbidden(APPROVE_MANUAL_PERMISSION))
            ));
        }
        assert_eq!(pending(&world, id), Some(ScaleRemovalStatus::InReview));

        usecase(&world)
            .handle(&approver, request(&world, true, 20))
            .await
            .unwrap();
        assert_eq!(pending(&world, id), None);
    }

    #[tokio::test]
    async fn the_path_id_is_checked_before_any_lookup() {
        let (world, _) = imported().await;
        let long = "x".repeat(201);

        for external_id in ["", "   ", "a\u{0}b", "a\nb", "a\u{7f}b", long.as_str()] {
            let mut report = request(&world, false, 30);
            report.external_id = external_id.to_string();
            report.scale_id = Uuid::now_v7();
            assert!(
                matches!(
                    usecase(&world).handle(&key(&world), report).await,
                    Err(UseCaseError::Domain(DomainError::Invalid {
                        field: "external_id",
                        ..
                    }))
                ),
                "{external_id:?}"
            );
        }
        for external_id in ["..", "%2e%2e", "a/b", "%2F", "%252F", "ção ñ"] {
            let mut report = request(&world, false, 30);
            report.external_id = external_id.to_string();
            assert_eq!(
                usecase(&world)
                    .handle(&key(&world), report)
                    .await
                    .unwrap()
                    .answer,
                PresenceAnswer::TicketNotFound,
                "{external_id}"
            );
        }
    }

    #[tokio::test]
    async fn the_clock_is_checked_ahead_clamped_and_below_the_floor() {
        let (world, id) = imported().await;

        assert!(matches!(
            send(&world, false, -400).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "clock_skew",
                ..
            }))
        ));
        assert!(matches!(
            send(&world, false, 600).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "observed_at",
                ..
            }))
        ));
        assert!(world.store.ticket(id).unwrap().scale_removals().is_empty());

        send(&world, false, -200).await.unwrap();
        let mark = world
            .store
            .ticket(id)
            .unwrap()
            .last_presence_observed_at()
            .unwrap();
        assert!(mark <= Utc::now());
    }

    #[tokio::test]
    async fn the_body_fields_are_checked() {
        let (world, _) = imported().await;
        let cases = [
            (None, Some("2026-10-29T14:00:00Z"), None, "present"),
            (Some(false), None, None, "observed_at"),
            (
                Some(false),
                Some("2026-10-29T14:00:00"),
                None,
                "observed_at",
            ),
            (
                Some(true),
                Some("2026-10-29T14:00:00Z"),
                Some("2026-10-29T13:00:00Z"),
                "removed_at_scale_at",
            ),
        ];

        for (present, observed, removed, field) in cases {
            let report = ReportScalePresenceRequest {
                present,
                observed_at: observed.map(str::to_string),
                removed_at_scale_at: removed.map(str::to_string),
                ..request(&world, false, 30)
            };
            match usecase(&world).handle(&key(&world), report).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field: got, .. })) => {
                    assert_eq!(got, field)
                }
                other => panic!("expected invalid {field}, got {:?}", other.is_ok()),
            }
        }
    }
}
