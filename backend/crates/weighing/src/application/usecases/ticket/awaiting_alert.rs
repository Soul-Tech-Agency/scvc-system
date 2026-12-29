use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::Actor;
use shared_kernel::events::{
    EventEnvelope, MissingProducer, MissingProduct, TicketAwaitingLinkDetected,
};
use shared_kernel::value_objects::PartnerType;

use super::TicketAliasMap;
use crate::application::repositories::traits::ticket_repository::AlertRequest;
use crate::enterprise::entities::scale::Scale;
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::awaiting_alert::AwaitingAlertMode;
use crate::enterprise::value_objects::stock_status::StockStatus;

pub type Clock = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;

pub fn system_clock() -> Clock {
    Arc::new(|| chrono::SubsecRound::trunc_subsecs(Utc::now(), 6))
}

pub fn missing_links(
    ticket: &Ticket,
    aliases: &TicketAliasMap,
) -> (Option<MissingProduct>, Option<MissingProducer>) {
    let product = ticket.product().and_then(|product| {
        let alias = aliases.product(product.alias_id())?;
        alias.product_id().is_none().then(|| MissingProduct {
            code: alias.external_id().to_string(),
            name: product.name().map(str::to_string),
        })
    });
    let producer = match ticket.participant(PartnerType::Producer) {
        None => Some(MissingProducer { code: None }),
        Some(participant) => aliases
            .participant(participant.alias_id())
            .filter(|alias| !alias.link().is_linked())
            .map(|alias| MissingProducer {
                code: Some(alias.external_id().to_string()),
            }),
    };
    (product, producer)
}

pub fn alert_request(
    actor: &Actor,
    mode: AwaitingAlertMode,
    now: DateTime<Utc>,
    scale: &Scale,
    ticket: &Ticket,
    aliases: &TicketAliasMap,
    catch_up_id: Option<&str>,
) -> Option<AlertRequest> {
    if mode != AwaitingAlertMode::Immediate || ticket.stock().status() != StockStatus::AwaitingLinks
    {
        return None;
    }
    let (missing_product, missing_producer) = missing_links(ticket, aliases);
    if missing_product.is_none() && missing_producer.is_none() {
        return None;
    }
    let catch_up_id = actor_is_integration(actor)
        .then_some(catch_up_id)
        .flatten()
        .map(str::to_string);
    let producer_name = ticket
        .participant(PartnerType::Producer)
        .and_then(|participant| participant.name())
        .map(str::to_string);
    let event = EventEnvelope::new(
        actor,
        &TicketAwaitingLinkDetected {
            owner_to_confirm: false,
            company_id: ticket.company_id(),
            scale_id: ticket.scale_id(),
            scale_name: scale.name().to_string(),
            responsible_user_id: scale.responsible_user_id(),
            ticket_id: ticket.id(),
            scale_code: ticket.scale_code().to_string(),
            second_weighing_at: ticket.second_weighing_at(),
            producer_name,
            missing_product,
            missing_producer,
            held: false,
        },
    );
    Some(AlertRequest {
        ticket_id: ticket.id(),
        company_id: ticket.company_id(),
        scale_id: ticket.scale_id(),
        catch_up_id,
        now,
        event,
    })
}

fn actor_is_integration(actor: &Actor) -> bool {
    matches!(
        actor.caller().kind(),
        shared_kernel::CallerKind::Integration(_)
    )
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::events::TicketAwaitingLinkDetected;
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, integration, moment, owner};
    use crate::application::usecases::ticket::register::{
        RegisterTicketRequest, RegisterTicketUseCase,
    };
    use crate::enterprise::value_objects::awaiting_alert::{AlertReason, AlertStatus};

    const DAY: &str = "2026-10-30T10:00:00-03:00";
    const NIGHT: &str = "2026-10-30T23:00:00-03:00";

    fn registering(world: &World, mode: AwaitingAlertMode, now: &str) -> RegisterTicketUseCase {
        let now = moment(now);
        RegisterTicketUseCase::new(world.store.clone(), world.sources())
            .with_alert_mode(mode)
            .with_clock(Arc::new(move || now))
    }

    fn numbered(world: &World, number: usize) -> RegisterTicketRequest {
        let mut request = world.request();
        request.external_id = format!("{number}");
        request
    }

    async fn arrive(
        world: &World,
        mode: AwaitingAlertMode,
        now: &str,
        request: RegisterTicketRequest,
        catch_up: Option<&str>,
    ) -> Ticket {
        let mut request = request;
        request.catch_up_id = catch_up.map(str::to_string);
        registering(world, mode, now)
            .handle(&integration(world.company_id, &["ticket:create"]), request)
            .await
            .unwrap()
            .data
    }

    fn sent(world: &World) -> Vec<TicketAwaitingLinkDetected> {
        world.store.published::<TicketAwaitingLinkDetected>()
    }

    #[tokio::test]
    async fn a_ticket_that_enters_awaiting_links_by_day_is_announced_at_once() {
        let world = World::new();

        let ticket = arrive(
            &world,
            AwaitingAlertMode::Immediate,
            DAY,
            world.request(),
            None,
        )
        .await;

        let alerts = world.store.alerts();
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].ticket_id, ticket.id());
        assert_eq!(
            (alerts[0].status, alerts[0].reason, alerts[0].due_at),
            (AlertStatus::Sent, AlertReason::Immediate, None)
        );
        let events = sent(&world);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].ticket_id, ticket.id());
        assert_eq!(events[0].scale_name, "Balança da matriz");
        assert_eq!(events[0].producer_name.as_deref(), Some("Magno"));
        assert_eq!(events[0].missing_product.as_ref().unwrap().code, "3");
        assert_eq!(
            events[0].missing_product.as_ref().unwrap().name.as_deref(),
            Some("SOJA")
        );
        assert_eq!(
            events[0].missing_producer.as_ref().unwrap().code.as_deref(),
            Some("15")
        );
        assert!(!events[0].held);
    }

    #[tokio::test]
    async fn the_hourly_mode_writes_no_alert() {
        let world = World::new();

        arrive(
            &world,
            AwaitingAlertMode::Hourly,
            DAY,
            world.request(),
            None,
        )
        .await;

        assert!(world.store.alerts().is_empty());
        assert!(sent(&world).is_empty());
    }

    #[tokio::test]
    async fn tickets_that_never_wait_for_links_are_not_announced() {
        let world = World::new().linked();
        arrive(
            &world,
            AwaitingAlertMode::Immediate,
            DAY,
            world.request(),
            None,
        )
        .await;
        let mut third_party = numbered(&world, 2);
        third_party.third_party = true;
        arrive(&world, AwaitingAlertMode::Immediate, DAY, third_party, None).await;

        assert!(world.store.alerts().is_empty());
    }

    #[tokio::test]
    async fn a_ticket_without_a_producer_names_no_producer_code() {
        let world = World::new();
        let mut request = world.request();
        request
            .participants
            .retain(|participant| participant.partner_type != "producer");

        arrive(&world, AwaitingAlertMode::Immediate, DAY, request, None).await;

        let events = sent(&world);
        assert_eq!(events[0].producer_name, None);
        assert_eq!(events[0].missing_producer.as_ref().unwrap().code, None);
    }

    #[tokio::test]
    async fn a_night_arrival_is_held_until_six() {
        let world = World::new();

        arrive(
            &world,
            AwaitingAlertMode::Immediate,
            NIGHT,
            world.request(),
            None,
        )
        .await;

        let alerts = world.store.alerts();
        assert_eq!(
            (alerts[0].status, alerts[0].reason),
            (AlertStatus::Held, AlertReason::Night)
        );
        assert_eq!(alerts[0].due_at, Some(moment("2026-10-31T06:00:00-03:00")));
        assert!(sent(&world).is_empty());
    }

    #[tokio::test]
    async fn the_catch_up_header_holds_the_alert_but_only_for_an_integration_key() {
        let world = World::new();
        arrive(
            &world,
            AwaitingAlertMode::Immediate,
            DAY,
            world.request(),
            Some("ep-1"),
        )
        .await;
        let mut by_user = numbered(&world, 2);
        by_user.catch_up_id = Some("ep-1".to_string());
        registering(&world, AwaitingAlertMode::Immediate, DAY)
            .handle(&owner(world.company_id), by_user)
            .await
            .unwrap();

        let alerts = world.store.alerts();
        assert_eq!(alerts[0].reason, AlertReason::CatchUp);
        assert_eq!(alerts[0].catch_up_id.as_deref(), Some("ep-1"));
        assert_eq!(alerts[1].reason, AlertReason::Immediate);
        assert_eq!(sent(&world).len(), 1);
    }

    #[tokio::test]
    async fn a_catch_up_batch_waits_ten_minutes_after_its_latest_ticket_up_to_two_hours() {
        let world = World::new();
        let start = moment(DAY);
        let at = |minutes: i64| (start + Duration::minutes(minutes)).to_rfc3339();
        for number in 0..3 {
            arrive(
                &world,
                AwaitingAlertMode::Immediate,
                &at(5 * number as i64),
                numbered(&world, number),
                Some("ep-1"),
            )
            .await;
        }
        let due: Vec<_> = world
            .store
            .alerts()
            .iter()
            .map(|alert| alert.due_at)
            .collect();
        assert_eq!(due, vec![Some(start + Duration::minutes(20)); 3]);

        for number in 3..24 {
            arrive(
                &world,
                AwaitingAlertMode::Immediate,
                &at(5 * number as i64),
                numbered(&world, number),
                Some("ep-1"),
            )
            .await;
        }
        let alerts = world.store.alerts();
        assert_eq!(alerts[0].due_at, Some(start + Duration::minutes(120)));
        assert_eq!(alerts[23].due_at, Some(start + Duration::minutes(120)));

        arrive(
            &world,
            AwaitingAlertMode::Immediate,
            &at(121),
            numbered(&world, 30),
            Some("ep-1"),
        )
        .await;
        let alerts = world.store.alerts();
        assert_eq!(alerts[24].due_at, Some(start + Duration::minutes(131)));
        assert_eq!(alerts[0].due_at, Some(start + Duration::minutes(120)));
    }

    #[tokio::test]
    async fn the_twenty_first_ticket_in_an_hour_is_held_for_the_next_hour() {
        let world = World::new();
        for number in 0..21 {
            arrive(
                &world,
                AwaitingAlertMode::Immediate,
                DAY,
                numbered(&world, number),
                None,
            )
            .await;
        }

        let alerts = world.store.alerts();
        assert_eq!(sent(&world).len(), 20);
        assert_eq!(alerts[20].reason, AlertReason::Ceiling);
        assert_eq!(alerts[20].due_at, Some(moment("2026-10-30T11:00:00-03:00")));
        arrive(
            &world,
            AwaitingAlertMode::Immediate,
            "2026-10-30T11:01:00-03:00",
            numbered(&world, 22),
            None,
        )
        .await;
        assert_eq!(world.store.alerts()[21].reason, AlertReason::Immediate);
    }

    #[tokio::test]
    async fn a_resend_that_moves_a_skipped_ticket_into_awaiting_links_is_announced_once() {
        let world = World::new();
        let mut without_product = world.request();
        without_product.product = None;
        arrive(
            &world,
            AwaitingAlertMode::Immediate,
            DAY,
            without_product,
            None,
        )
        .await;
        assert!(world.store.alerts().is_empty());

        arrive(
            &world,
            AwaitingAlertMode::Immediate,
            DAY,
            world.request(),
            None,
        )
        .await;
        let mut again = world.request();
        again.gross_weight_kg += 100;
        arrive(&world, AwaitingAlertMode::Immediate, DAY, again, None).await;

        assert_eq!(world.store.alerts().len(), 1);
        assert_eq!(sent(&world).len(), 1);
    }

    #[tokio::test]
    async fn a_ticket_already_waiting_when_the_mode_turns_on_gets_no_alert() {
        let world = World::new();
        arrive(
            &world,
            AwaitingAlertMode::Hourly,
            DAY,
            world.request(),
            None,
        )
        .await;
        let mut resend = world.request();
        resend.gross_weight_kg += 100;

        arrive(&world, AwaitingAlertMode::Immediate, DAY, resend, None).await;

        assert!(world.store.alerts().is_empty());
        let _ = Uuid::nil();
    }
}
