use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct WeighingTicketDirectory {
    pool: PgPool,
}

impl WeighingTicketDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn to_info(ticket: weighing::TicketSummary) -> finance::TicketInfo {
    finance::TicketInfo {
        id: ticket.id,
        direction: ticket.direction,
        net_weight_kg: ticket.net_weight_kg,
        carrier_id: ticket.carrier_id,
        second_weighing_at: ticket.second_weighing_at,
    }
}

#[async_trait]
impl finance::TicketDirectory for WeighingTicketDirectory {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<finance::TicketInfo>, UseCaseError> {
        Ok(weighing::find_tickets(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(to_info)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    #[test]
    fn maps_a_ticket_without_its_plates() {
        let id = Uuid::now_v7();
        let carrier_id = Uuid::now_v7();
        let at = Utc::now();

        let info = to_info(weighing::TicketSummary {
            id,
            direction: "inbound".into(),
            net_weight_kg: 32_000,
            carrier_id: Some(carrier_id),
            tractor_plate: Some("ABC1D23".into()),
            trailer_plates: vec!["XYZ9K87".into()],
            second_weighing_at: at,
        });

        assert_eq!(
            info,
            finance::TicketInfo {
                id,
                direction: "inbound".into(),
                net_weight_kg: 32_000,
                carrier_id: Some(carrier_id),
                second_weighing_at: at,
            }
        );
    }
}
