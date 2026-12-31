use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::{
    ActionPerformed, AwaitingSummaryReason, EventEnvelope, MissingProduct,
    TicketAwaitingLinkDetected, TicketsAwaitingLinkSummarized,
};
use shared_kernel::{Actor, Caller, UseCaseError, root_cause};
use uuid::Uuid;

use super::awaiting_alert::{Clock, system_clock};
use crate::application::repositories::traits::ticket_repository::{
    AlertSettlement, DueAlert, DueScale, TicketRepository,
};
use crate::application::usecases::require_system_caller;
use crate::enterprise::value_objects::awaiting_alert::{
    AlertReason, MAX_LISTED_PRODUCTS, SUMMARY_ABOVE, hour_start, in_quiet_hours, is_morning,
    next_catch_up_summary, next_morning,
};

const ACTION: &str = "weighing.ticket_alert.dispatch";

pub struct DispatchAwaitingAlertsRequest;

pub struct DispatchAwaitingAlertsResponse {
    pub messages: usize,
    /// The failures the run went on after.
    pub failures: Vec<UseCaseError>,
}

pub struct DispatchAwaitingAlertsUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    clock: Clock,
}

impl DispatchAwaitingAlertsUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>) -> Self {
        Self {
            ticket_repository,
            clock: system_clock(),
        }
    }

    #[cfg(test)]
    pub fn with_clock(mut self, clock: Clock) -> Self {
        self.clock = clock;
        self
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: DispatchAwaitingAlertsRequest,
    ) -> Result<DispatchAwaitingAlertsResponse, UseCaseError> {
        require_system_caller(caller)?;

        let now = (self.clock)();
        let mut messages = 0;
        let mut failures = Vec::new();
        let mut tried: Vec<Uuid> = Vec::new();
        loop {
            let before = tried.len();
            match self.dispatch_next(caller, now, &mut tried).await {
                Ok(Some(sent)) => messages += sent,
                Ok(None) => break,
                Err(error) => {
                    let scale_id = tried[before..].last();
                    tracing::error!(
                        ?scale_id,
                        error = %root_cause(&error),
                        "the scale's awaiting alerts could not be sent; the other scales go on"
                    );
                    failures.push(error);
                    if tried.len() == before {
                        break;
                    }
                }
            }
        }
        Ok(DispatchAwaitingAlertsResponse { messages, failures })
    }

    async fn dispatch_next(
        &self,
        caller: &Caller,
        now: DateTime<Utc>,
        tried: &mut Vec<Uuid>,
    ) -> Result<Option<usize>, UseCaseError> {
        let Some(batch) = self
            .ticket_repository
            .begin_alert_dispatch(now, tried)
            .await?
        else {
            return Ok(None);
        };
        let scale = batch.scale().clone();
        let actor = Actor::system(caller.request_id(), scale.company_id);
        let settlement = plan(&actor, now, &scale);
        let messages = settlement.events.len();
        batch.settle(settlement).await?;
        Ok(Some(messages))
    }
}

fn plan(actor: &Actor, now: DateTime<Utc>, scale: &DueScale) -> AlertSettlement {
    let mut settlement = AlertSettlement {
        at: Some(now),
        ..AlertSettlement::default()
    };
    let (live, dropped): (Vec<&DueAlert>, Vec<&DueAlert>) =
        scale.alerts.iter().partition(|alert| {
            alert.awaiting && (alert.missing_product.is_some() || alert.missing_producer.is_some())
        });
    settlement.dropped = dropped.iter().map(|alert| alert.ticket_id).collect();

    if in_quiet_hours(now) {
        settlement.postponed = live
            .iter()
            .filter(|alert| alert.reason != AlertReason::Night)
            .map(|alert| alert.ticket_id)
            .collect();
        settlement.postponed_to = Some(next_morning(now));
        return settlement;
    }

    let is_morning_row = |alert: &&DueAlert| {
        alert.reason == AlertReason::Night
            || (alert.reason != AlertReason::Immediate && is_morning(alert.due_at))
    };
    let (morning, daytime): (Vec<&DueAlert>, Vec<&DueAlert>) =
        live.into_iter().partition(|alert| is_morning_row(alert));
    let daytime = match next_catch_up_summary(now, scale.last_catch_up_summary_at) {
        Some(next) => {
            let (waiting, daytime): (Vec<&DueAlert>, Vec<&DueAlert>) = daytime
                .into_iter()
                .partition(|alert| alert.reason == AlertReason::CatchUp);
            settlement.postponed = waiting.iter().map(|alert| alert.ticket_id).collect();
            settlement.postponed_to = Some(next);
            daytime
        }
        None => daytime,
    };

    let mut groups: BTreeMap<GroupKey, Vec<&DueAlert>> = BTreeMap::new();
    for alert in daytime {
        let key = match alert.reason {
            AlertReason::CatchUp => (AlertReasonKey(alert.reason), DateTime::UNIX_EPOCH),
            _ => (AlertReasonKey(alert.reason), alert.due_at),
        };
        groups.entry(key).or_default().push(alert);
    }
    for ((reason, _), rows) in groups {
        summarize(
            actor,
            scale,
            &mut settlement,
            summary_reason(reason.0),
            &rows,
        );
    }

    if morning.len() > SUMMARY_ABOVE {
        summarize(
            actor,
            scale,
            &mut settlement,
            AwaitingSummaryReason::Night,
            &morning,
        );
    } else {
        let (nights, moved): (Vec<&DueAlert>, Vec<&DueAlert>) = morning
            .into_iter()
            .partition(|alert| alert.reason == AlertReason::Night);
        for alert in &nights {
            settlement.events.push(single(actor, scale, alert));
            settlement.sent.push(alert.ticket_id);
        }
        if !nights.is_empty() {
            settlement
                .actions
                .push(action(actor, scale, "night_single", &nights));
        }
        for reason in [AlertReason::CatchUp, AlertReason::Ceiling] {
            let rows: Vec<&DueAlert> = moved
                .iter()
                .copied()
                .filter(|alert| alert.reason == reason)
                .collect();
            if !rows.is_empty() {
                summarize(actor, scale, &mut settlement, summary_reason(reason), &rows);
            }
        }
    }
    settlement
}

type GroupKey = (AlertReasonKey, DateTime<Utc>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AlertReasonKey(AlertReason);

impl Ord for AlertReasonKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.as_str().cmp(other.0.as_str())
    }
}

impl PartialOrd for AlertReasonKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn summary_reason(reason: AlertReason) -> AwaitingSummaryReason {
    match reason {
        AlertReason::CatchUp => AwaitingSummaryReason::CatchUp,
        AlertReason::Ceiling | AlertReason::Immediate => AwaitingSummaryReason::Ceiling,
        AlertReason::Night => AwaitingSummaryReason::Night,
    }
}

fn single(actor: &Actor, scale: &DueScale, alert: &DueAlert) -> EventEnvelope {
    EventEnvelope::new(
        actor,
        &TicketAwaitingLinkDetected {
            owner_to_confirm: false,
            company_id: scale.company_id,
            scale_id: scale.scale_id,
            scale_name: scale.scale_name.clone(),
            responsible_user_id: scale.responsible_user_id,
            ticket_id: alert.ticket_id,
            scale_code: alert.scale_code.clone(),
            second_weighing_at: alert.second_weighing_at,
            producer_name: alert.producer_name.clone(),
            missing_product: alert.missing_product.clone(),
            missing_producer: alert.missing_producer.clone(),
            held: true,
        },
    )
}

fn summarize(
    actor: &Actor,
    scale: &DueScale,
    settlement: &mut AlertSettlement,
    reason: AwaitingSummaryReason,
    rows: &[&DueAlert],
) {
    let mut products: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut producers: Vec<&str> = Vec::new();
    for alert in rows {
        if let Some(product) = &alert.missing_product {
            let name = products.entry(product.code.clone()).or_default();
            if name.is_none() {
                name.clone_from(&product.name);
            }
        }
        if let Some(code) = alert
            .missing_producer
            .as_ref()
            .and_then(|producer| producer.code.as_deref())
            && !producers.contains(&code)
        {
            producers.push(code);
        }
    }
    let from = rows.iter().map(|alert| alert.second_weighing_at).min();
    let to = rows.iter().map(|alert| alert.second_weighing_at).max();
    let (Some(from), Some(to)) = (from, to) else {
        return;
    };
    let product_code_count = products.len() as i64;
    settlement.events.push(EventEnvelope::new(
        actor,
        &TicketsAwaitingLinkSummarized {
            company_id: scale.company_id,
            scale_id: scale.scale_id,
            scale_name: scale.scale_name.clone(),
            responsible_user_id: scale.responsible_user_id,
            reason,
            ticket_count: rows.len() as i64,
            from,
            to,
            product_codes: products
                .into_iter()
                .take(MAX_LISTED_PRODUCTS)
                .map(|(code, name)| MissingProduct { code, name })
                .collect(),
            product_code_count,
            producer_code_count: producers.len() as i64,
            ceiling_window_start: (reason == AwaitingSummaryReason::Ceiling)
                .then(|| rows.iter().map(|alert| alert.created_at).min())
                .flatten()
                .map(hour_start),
        },
    ));
    settlement
        .sent
        .extend(rows.iter().map(|alert| alert.ticket_id));
    settlement
        .actions
        .push(action(actor, scale, "summary", rows));
}

fn action(actor: &Actor, scale: &DueScale, kind: &str, rows: &[&DueAlert]) -> ActionPerformed {
    ActionPerformed::new(actor, ACTION, "scale", scale.scale_id).after(json!({
        "kind": kind,
        "ticket_count": rows.len(),
        "ticket_ids": rows.iter().map(|alert| alert.ticket_id).collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::CallerKind;
    use shared_kernel::value_objects::PartnerType;

    use super::*;
    use crate::application::usecases::fixtures::{World, integration, moment, system_caller};
    use crate::application::usecases::ticket::register::{
        RegisterTicketRequest, RegisterTicketUseCase,
    };
    use crate::enterprise::entities::ticket::Ticket;
    use crate::enterprise::value_objects::awaiting_alert::{AlertStatus, AwaitingAlertMode};

    const DAY: &str = "2026-10-30T10:00:00-03:00";
    const NIGHT: &str = "2026-10-30T23:00:00-03:00";
    const MORNING: &str = "2026-10-31T06:00:00-03:00";

    async fn arrive(
        world: &World,
        now: &str,
        number: usize,
        catch_up: Option<&str>,
        edit: impl FnOnce(&mut RegisterTicketRequest),
    ) -> Ticket {
        let at = moment(now);
        let mut request = world.request();
        request.external_id = format!("{number}");
        request.catch_up_id = catch_up.map(str::to_string);
        request.second_weighing_at = at;
        request.first_weighing_at = at - Duration::minutes(30);
        edit(&mut request);
        RegisterTicketUseCase::new(world.store.clone(), world.sources())
            .with_alert_mode(AwaitingAlertMode::Immediate)
            .with_clock(Arc::new(move || at))
            .handle(&integration(world.company_id, &["ticket:create"]), request)
            .await
            .unwrap()
            .data
    }

    async fn run(world: &World, now: &str) -> usize {
        let at = moment(now);
        DispatchAwaitingAlertsUseCase::new(world.store.clone())
            .with_clock(Arc::new(move || at))
            .handle(&system_caller(), DispatchAwaitingAlertsRequest)
            .await
            .unwrap()
            .messages
    }

    fn summaries(world: &World) -> Vec<TicketsAwaitingLinkSummarized> {
        world.store.published::<TicketsAwaitingLinkSummarized>()
    }

    fn singles(world: &World) -> Vec<TicketAwaitingLinkDetected> {
        world.store.published::<TicketAwaitingLinkDetected>()
    }

    fn dispatch_actions(world: &World) -> Vec<ActionPerformed> {
        world
            .store
            .actions()
            .into_iter()
            .filter(|action| action.action == ACTION)
            .collect()
    }

    fn statuses(world: &World) -> Vec<AlertStatus> {
        world
            .store
            .alerts()
            .iter()
            .map(|alert| alert.status)
            .collect()
    }

    #[tokio::test]
    async fn only_system_may_dispatch() {
        let world = World::new();
        let caller = Caller::new(None, CallerKind::Anonymous);

        let result = DispatchAwaitingAlertsUseCase::new(world.store.clone())
            .handle(&caller, DispatchAwaitingAlertsRequest)
            .await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn a_catch_up_batch_goes_as_one_summary_once_it_is_due() {
        let world = World::new();
        for number in 0..3 {
            arrive(&world, DAY, number, Some("ep-1"), |request| {
                request.product.as_mut().unwrap().external_id = format!("{}", 3 + number % 2);
                request.participants[0].external_id = format!("{}", 15 + number);
            })
            .await;
        }
        assert_eq!(run(&world, "2026-10-30T10:09:00-03:00").await, 0);

        let messages = run(&world, "2026-10-30T10:10:00-03:00").await;
        let again = run(&world, "2026-10-30T10:30:00-03:00").await;

        assert_eq!((messages, again), (1, 0));
        let summary = &summaries(&world)[0];
        assert_eq!(summary.reason, AwaitingSummaryReason::CatchUp);
        assert_eq!(summary.ticket_count, 3);
        assert_eq!(summary.product_code_count, 2);
        assert_eq!(summary.producer_code_count, 3);
        assert_eq!(
            summary
                .product_codes
                .iter()
                .map(|product| product.code.as_str())
                .collect::<Vec<_>>(),
            ["3", "4"]
        );
        assert!(singles(&world).is_empty());
        assert_eq!(statuses(&world), vec![AlertStatus::Sent; 3]);
        assert_eq!(dispatch_actions(&world).len(), 1);
    }

    #[tokio::test]
    async fn catch_up_batches_of_one_scale_due_together_share_one_summary_whatever_their_ids() {
        let world = World::new();
        for number in 0..3 {
            arrive(&world, DAY, number, Some(&format!("ep-{number}")), |_| {}).await;
        }

        let messages = run(&world, "2026-10-30T10:10:00-03:00").await;

        assert_eq!(messages, 1);
        assert_eq!(summaries(&world)[0].ticket_count, 3);
    }

    #[tokio::test]
    async fn catch_up_summaries_of_one_scale_keep_ten_minutes_apart_whatever_their_ids() {
        let world = World::new();
        for (number, minute) in [(0, "00"), (1, "01"), (2, "02"), (3, "15")] {
            arrive(
                &world,
                &format!("2026-10-30T10:{minute}:00-03:00"),
                number,
                Some(&format!("ep-{number}")),
                |_| {},
            )
            .await;
        }

        let first = run(&world, "2026-10-30T10:10:00-03:00").await;
        let too_soon = [
            run(&world, "2026-10-30T10:11:00-03:00").await,
            run(&world, "2026-10-30T10:12:00-03:00").await,
            run(&world, "2026-10-30T10:19:00-03:00").await,
        ];
        let second = run(&world, "2026-10-30T10:20:00-03:00").await;
        let third = run(&world, "2026-10-30T10:25:00-03:00").await;
        let fourth = run(&world, "2026-10-30T10:30:00-03:00").await;

        assert_eq!(
            (first, too_soon, second, third, fourth),
            (1, [0, 0, 0], 1, 0, 1)
        );
        let counts: Vec<i64> = summaries(&world)
            .iter()
            .map(|summary| summary.ticket_count)
            .collect();
        assert_eq!(counts, [1, 2, 1]);
        assert_eq!(statuses(&world), vec![AlertStatus::Sent; 4]);
    }

    #[tokio::test]
    async fn the_ceiling_summary_names_the_start_of_its_hour() {
        let world = World::new();
        for number in 0..21 {
            arrive(&world, "2026-10-30T10:40:00-03:00", number, None, |_| {}).await;
        }

        run(&world, "2026-10-30T11:00:00-03:00").await;

        let summary = &summaries(&world)[0];
        assert_eq!(summary.reason, AwaitingSummaryReason::Ceiling);
        assert_eq!(
            summary.ceiling_window_start,
            Some(moment("2026-10-30T10:00:00-03:00"))
        );
        assert_eq!(summary.from, moment("2026-10-30T10:40:00-03:00"));
    }

    #[tokio::test]
    async fn a_ceiling_summary_postponed_by_the_night_names_the_hour_the_tickets_came_in() {
        let world = World::new();
        for number in 0..21 {
            arrive(&world, "2026-10-30T21:40:00-03:00", number, None, |_| {}).await;
        }

        assert_eq!(run(&world, "2026-10-30T22:00:00-03:00").await, 0);
        run(&world, MORNING).await;

        let summary = &summaries(&world)[0];
        assert_eq!(summary.reason, AwaitingSummaryReason::Ceiling);
        assert_eq!(
            summary.ceiling_window_start,
            Some(moment("2026-10-30T21:00:00-03:00"))
        );
    }

    #[tokio::test]
    async fn a_summary_counts_only_distinct_producer_codes_that_exist() {
        let world = World::new();
        arrive(&world, DAY, 1, Some("ep-1"), |_| {}).await;
        arrive(&world, DAY, 2, Some("ep-1"), |_| {}).await;
        arrive(&world, DAY, 3, Some("ep-1"), |request| {
            request
                .participants
                .retain(|participant| participant.partner_type != "producer");
        })
        .await;

        run(&world, "2026-10-30T10:10:00-03:00").await;

        let summary = &summaries(&world)[0];
        assert_eq!(summary.ticket_count, 3);
        assert_eq!(summary.producer_code_count, 1);
    }

    #[tokio::test]
    async fn a_summary_carries_no_producer_name_or_code() {
        let world = World::new();
        arrive(&world, DAY, 1, Some("ep-1"), |_| {}).await;

        run(&world, "2026-10-30T10:10:00-03:00").await;

        let text = serde_json::to_string(&world.store.events()).unwrap();
        assert!(!text.contains("Magno"));
        let action = serde_json::to_string(&dispatch_actions(&world)).unwrap();
        assert!(!action.contains("Magno"));
    }

    #[tokio::test]
    async fn a_summary_lists_at_most_ten_product_codes_and_counts_all() {
        let world = World::new();
        for number in 0..12 {
            arrive(&world, DAY, number, Some("ep-1"), |request| {
                request.product.as_mut().unwrap().external_id = format!("p{number:02}");
            })
            .await;
        }

        run(&world, "2026-10-30T10:10:00-03:00").await;

        let summary = &summaries(&world)[0];
        assert_eq!(summary.product_codes.len(), 10);
        assert_eq!(summary.product_code_count, 12);
    }

    #[tokio::test]
    async fn tickets_linked_or_gone_meanwhile_are_dropped_not_announced() {
        let world = World::new();
        let linked = arrive(&world, DAY, 1, Some("ep-1"), |_| {}).await;
        let removed = arrive(&world, DAY, 2, Some("ep-1"), |request| {
            request.product.as_mut().unwrap().external_id = "9".to_string();
            request.participants[0].external_id = "99".to_string();
        })
        .await;
        let kept = arrive(&world, DAY, 3, Some("ep-1"), |request| {
            request.product.as_mut().unwrap().external_id = "8".to_string();
            request.participants[0].external_id = "88".to_string();
        })
        .await;
        let soybean = world.soybean;
        let magno = world.magno;
        let alias = world.product_alias_of("3");
        world
            .store
            .update_product_alias(alias.id(), |alias| alias.relink(Some(soybean)).unwrap());
        let producer = world.alias_of(PartnerType::Producer, "15");
        world.store.update_participant_alias(producer.id(), |alias| {
            alias.relink(crate::enterprise::value_objects::participant_link::ParticipantLink::Partner(magno)).unwrap();
        });
        world.store.update_ticket(removed.id(), |ticket| {
            ticket.remove_for_test();
        });

        run(&world, "2026-10-30T10:10:00-03:00").await;

        let by_ticket = |id| {
            world
                .store
                .alerts()
                .into_iter()
                .find(|alert| alert.ticket_id == id)
                .unwrap()
                .status
        };
        assert_eq!(by_ticket(linked.id()), AlertStatus::Dropped);
        assert_eq!(by_ticket(removed.id()), AlertStatus::Dropped);
        assert_eq!(by_ticket(kept.id()), AlertStatus::Sent);
        assert_eq!(summaries(&world)[0].ticket_count, 1);
    }

    #[tokio::test]
    async fn night_tickets_go_at_six_as_singles_when_three_or_fewer() {
        let world = World::new();
        for number in 0..3 {
            arrive(&world, NIGHT, number, None, |_| {}).await;
        }
        assert_eq!(run(&world, "2026-10-31T05:59:00-03:00").await, 0);

        let messages = run(&world, MORNING).await;

        assert_eq!(messages, 3);
        let events = singles(&world);
        assert_eq!(events.len(), 3);
        assert!(events.iter().all(|event| event.held));
        assert!(summaries(&world).is_empty());
        assert_eq!(statuses(&world), vec![AlertStatus::Sent; 3]);
    }

    #[tokio::test]
    async fn more_than_three_night_tickets_go_as_one_summary() {
        let world = World::new();
        for number in 0..4 {
            arrive(&world, NIGHT, number, None, |_| {}).await;
        }

        let messages = run(&world, MORNING).await;

        assert_eq!(messages, 1);
        assert!(singles(&world).is_empty());
        let summary = &summaries(&world)[0];
        assert_eq!(summary.reason, AwaitingSummaryReason::Night);
        assert_eq!(summary.ticket_count, 4);
    }

    #[tokio::test]
    async fn a_catch_up_batch_due_at_night_waits_for_the_morning_summary() {
        let world = World::new();
        arrive(&world, "2026-10-30T21:55:00-03:00", 1, Some("ep-1"), |_| {}).await;
        arrive(&world, NIGHT, 2, None, |_| {}).await;

        assert_eq!(run(&world, "2026-10-30T22:05:00-03:00").await, 0);
        assert_eq!(world.store.alerts()[0].due_at, Some(moment(MORNING)),);
        let messages = run(&world, MORNING).await;

        assert_eq!(messages, 2);
        assert_eq!(summaries(&world)[0].reason, AwaitingSummaryReason::CatchUp);
        assert_eq!(singles(&world).len(), 1);
    }

    #[tokio::test]
    async fn the_ceiling_overflow_goes_as_one_summary_when_the_hour_ends() {
        let world = World::new();
        for number in 0..23 {
            arrive(&world, DAY, number, None, |_| {}).await;
        }
        assert_eq!(singles(&world).len(), 20);
        assert_eq!(run(&world, "2026-10-30T10:59:00-03:00").await, 0);

        let messages = run(&world, "2026-10-30T11:00:00-03:00").await;

        assert_eq!(messages, 1);
        let summary = &summaries(&world)[0];
        assert_eq!(summary.reason, AwaitingSummaryReason::Ceiling);
        assert_eq!(summary.ticket_count, 3);
    }
}
