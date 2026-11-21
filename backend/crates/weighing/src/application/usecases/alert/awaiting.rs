use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope, TicketsAwaitingStockDetected};
use shared_kernel::{Actor, Caller, UseCaseError};

use crate::application::repositories::TicketRepository;
use crate::application::usecases::require_system;

pub struct AlertAwaitingTicketsRequest;

pub struct AlertAwaitingTicketsResponse {
    pub scales: u64,
    pub tickets: u64,
}

pub struct AlertAwaitingTicketsUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
}

impl AlertAwaitingTicketsUseCase {
    pub(crate) fn new(ticket_repository: Arc<dyn TicketRepository>) -> Self {
        Self { ticket_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: AlertAwaitingTicketsRequest,
    ) -> Result<AlertAwaitingTicketsResponse, UseCaseError> {
        require_system(caller)?;

        let now = Utc::now();
        let (mut scales, mut tickets) = (0, 0);
        for group in self.ticket_repository.alert_groups(now).await? {
            let actor = Actor::system(caller.request_id(), group.company_id);
            let alert = group.clone();
            let alerted = self
                .ticket_repository
                .alert(
                    &group,
                    now,
                    Box::new(move |count| {
                        let action = ActionPerformed::new(
                            &actor,
                            "weighing.scale.alert_awaiting",
                            "scale",
                            alert.scale_id,
                        )
                        .after(json!({ "tickets": count }));
                        let event = EventEnvelope::new(
                            &actor,
                            &TicketsAwaitingStockDetected {
                                company_id: alert.company_id,
                                scale_id: alert.scale_id,
                                scale_name: alert.scale_name,
                                responsible_user_id: alert.responsible_user_id,
                                ticket_count: i64::try_from(count).unwrap_or(i64::MAX),
                            },
                        );
                        (action, vec![event])
                    }),
                )
                .await?;
            if alerted > 0 {
                scales += 1;
                tickets += alerted;
            }
        }

        Ok(AlertAwaitingTicketsResponse { scales, tickets })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, owner};
    use crate::enterprise::entities::Ticket;
    use crate::enterprise::entities::scale::tests::scale;
    use crate::enterprise::entities::ticket::TicketParts;
    use crate::enterprise::entities::ticket::tests::{fields, ticket};

    fn arrived(ticket: Ticket, hours_ago: i64) -> Ticket {
        Ticket::restore(TicketParts {
            id: ticket.id(),
            company_id: ticket.company_id(),
            scale_id: ticket.scale_id(),
            external_id: ticket.external_id().into(),
            scale_code: ticket.scale_code().into(),
            direction: ticket.direction(),
            tare_weight_kg: ticket.tare_weight_kg(),
            gross_weight_kg: ticket.gross_weight_kg(),
            first_weighing_at: ticket.first_weighing_at(),
            second_weighing_at: ticket.second_weighing_at(),
            tractor_plate: ticket.tractor_plate().cloned(),
            trailer_plates: ticket.trailer_plates().to_vec(),
            product: ticket.product().cloned(),
            participants: ticket.participants().to_vec(),
            discounts: ticket.discounts().to_vec(),
            third_party: ticket.third_party(),
            sent_fingerprint: ticket.sent_fingerprint().into(),
            stock: ticket.stock().clone(),
            created_at: Utc::now() - Duration::hours(hours_ago),
            deleted_at: ticket.deleted_at(),
        })
        .unwrap()
    }

    #[tokio::test]
    async fn alerts_each_scale_once_per_day_about_tickets_stuck_for_a_day() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        for hours in [25, 30] {
            fake.add_ticket(arrived(ticket(fields(company, scale.id())), hours));
        }
        fake.add_ticket(arrived(ticket(fields(company, scale.id())), 23));
        let mut removed = arrived(ticket(fields(company, scale.id())), 40);
        removed.remove().unwrap();
        fake.add_ticket(removed);
        let usecase = AlertAwaitingTicketsUseCase::new(fake.clone());

        let first = usecase
            .handle(&Caller::system(None), AlertAwaitingTicketsRequest)
            .await
            .unwrap();
        let second = usecase
            .handle(&Caller::system(None), AlertAwaitingTicketsRequest)
            .await
            .unwrap();

        assert_eq!((first.scales, first.tickets), (1, 2));
        assert_eq!((second.scales, second.tickets), (0, 0));
        let event: TicketsAwaitingStockDetected = fake.events()[0].decode().unwrap();
        assert_eq!(event.scale_id, scale.id());
        assert_eq!(event.scale_name, scale.name());
        assert_eq!(event.responsible_user_id, scale.responsible_user_id());
        assert_eq!(event.ticket_count, 2);
        assert_eq!(fake.actions()[0].action, "weighing.scale.alert_awaiting");
        assert_eq!(fake.actions()[0].company_id, Some(company));
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let result = AlertAwaitingTicketsUseCase::new(FakeWeighing::new())
            .handle(owner(Uuid::now_v7()).caller(), AlertAwaitingTicketsRequest)
            .await;

        assert!(is_forbidden(&result));
    }
}
