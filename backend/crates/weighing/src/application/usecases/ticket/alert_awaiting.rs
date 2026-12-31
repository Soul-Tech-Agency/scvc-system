use std::sync::Arc;

use chrono::{Duration, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope, TicketsAwaitingStockDetected};
use shared_kernel::{Actor, Caller, UseCaseError};

use crate::application::repositories::traits::ticket_repository::{
    AwaitingScale, TicketRepository,
};
use crate::application::usecases::require_system_caller;
use crate::enterprise::value_objects::weights::moment;

const WAIT: Duration = Duration::hours(24);

pub struct AlertAwaitingTicketsRequest;

pub struct AlertAwaitingTicketsResponse {
    pub data: Vec<AwaitingScale>,
}

pub struct AlertAwaitingTicketsUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
}

impl AlertAwaitingTicketsUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>) -> Self {
        Self { ticket_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: AlertAwaitingTicketsRequest,
    ) -> Result<AlertAwaitingTicketsResponse, UseCaseError> {
        require_system_caller(caller)?;

        let now = moment(Utc::now());
        let groups = self.ticket_repository.awaiting_alerts(now - WAIT).await?;
        for group in &groups {
            let actor = Actor::system(caller.request_id(), group.company_id);
            let event = EventEnvelope::new(
                &actor,
                &TicketsAwaitingStockDetected {
                    company_id: group.company_id,
                    scale_id: group.scale_id,
                    scale_name: group.scale_name.clone(),
                    responsible_user_id: group.responsible_user_id,
                    ticket_count: group.ticket_ids.len() as i64,
                },
            );
            let action = ActionPerformed::new(
                &actor,
                "weighing.ticket.alert_awaiting",
                "scale",
                group.scale_id,
            )
            .after(json!({
                "ticket_ids": group.ticket_ids,
                "alerted_at": now,
            }));
            self.ticket_repository
                .mark_alerted(&group.ticket_ids, now, &action, &event)
                .await?;
        }

        Ok(AlertAwaitingTicketsResponse { data: groups })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, system_caller};
    use crate::enterprise::entities::ticket::Ticket;
    use crate::enterprise::value_objects::stock_status::StockStatus;

    fn usecase(world: &World) -> AlertAwaitingTicketsUseCase {
        AlertAwaitingTicketsUseCase::new(world.store.clone())
    }

    async fn awaiting(world: &World, external_id: &str, hours: i64, third_party: bool) -> Ticket {
        let mut request = world.request();
        request.external_id = external_id.to_string();
        request.third_party = third_party;
        let ticket = world.import_request(request).await;
        world.store.update_ticket(ticket.id(), |stored| {
            *stored = stored
                .clone()
                .arrived_at(Utc::now() - Duration::hours(hours));
        });
        ticket
    }

    #[tokio::test]
    async fn tickets_stuck_for_a_day_are_alerted_once_per_scale() {
        let world = World::new();
        let old = awaiting(&world, "1", 25, false).await;
        let older = awaiting(&world, "2", 48, false).await;
        awaiting(&world, "3", 23, false).await;
        awaiting(&world, "4", 30, true).await;
        world.store.forget_writes();

        let groups = usecase(&world)
            .handle(&system_caller(), AlertAwaitingTicketsRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(groups.len(), 1);
        let mut expected = vec![old.id(), older.id()];
        expected.sort();
        assert_eq!(groups[0].ticket_ids, expected);
        let alerts = world.store.published::<TicketsAwaitingStockDetected>();
        assert_eq!(
            alerts,
            [TicketsAwaitingStockDetected {
                company_id: world.company_id,
                scale_id: world.scale.id(),
                scale_name: "Balança da matriz".to_string(),
                responsible_user_id: world.scale.responsible_user_id(),
                ticket_count: 2,
            }]
        );
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "weighing.ticket.alert_awaiting");
        assert_eq!(actions[0].actor, CallerKind::System);
        assert!(
            world
                .store
                .ticket(old.id())
                .unwrap()
                .stock()
                .alerted_at()
                .is_some()
        );
    }

    #[tokio::test]
    async fn a_ticket_alerted_in_the_last_day_waits_for_the_next_one() {
        let world = World::new();
        let ticket = awaiting(&world, "1", 50, false).await;

        usecase(&world)
            .handle(&system_caller(), AlertAwaitingTicketsRequest)
            .await
            .unwrap();
        let again = usecase(&world)
            .handle(&system_caller(), AlertAwaitingTicketsRequest)
            .await
            .unwrap()
            .data;

        assert!(again.is_empty());
        world.store.update_ticket(ticket.id(), |stored| {
            stored.mark_alerted(Utc::now() - Duration::hours(25));
        });
        let next_day = usecase(&world)
            .handle(&system_caller(), AlertAwaitingTicketsRequest)
            .await
            .unwrap()
            .data;
        assert_eq!(next_day.len(), 1);
    }

    #[tokio::test]
    async fn third_party_removed_and_stocked_tickets_never_alert() {
        let world = World::new().linked();
        awaiting(&world, "1", 30, true).await;
        let requested = awaiting(&world, "2", 30, false).await;
        assert_eq!(requested.stock().status(), StockStatus::Requested);
        let unlinked = World::new();
        let removed = awaiting(&unlinked, "3", 30, false).await;
        unlinked
            .store
            .update_ticket(removed.id(), |ticket| ticket.remove().unwrap());

        for world in [&world, &unlinked] {
            assert!(
                usecase(world)
                    .handle(&system_caller(), AlertAwaitingTicketsRequest)
                    .await
                    .unwrap()
                    .data
                    .is_empty()
            );
        }
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &Caller::new(None, CallerKind::User(Uuid::now_v7())),
                    AlertAwaitingTicketsRequest
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
