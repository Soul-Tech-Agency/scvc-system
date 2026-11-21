use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct TicketSummary {
    pub id: Uuid,
    pub direction: String,
    pub net_weight_kg: i32,
    pub carrier_id: Option<Uuid>,
    pub tractor_plate: Option<String>,
    pub trailer_plates: Vec<String>,
    pub second_weighing_at: DateTime<Utc>,
}

const FIND_TICKETS: &str = "
SELECT t.id, t.direction, t.net_weight_kg, ca.partner_id AS carrier_id,
       t.tractor_plate, t.trailer_plates, t.second_weighing_at
FROM weighing.tickets t
LEFT JOIN weighing.ticket_participants cp
  ON cp.company_id = t.company_id AND cp.ticket_id = t.id AND cp.partner_type = 'carrier'
LEFT JOIN weighing.participant_aliases ca ON ca.company_id = cp.company_id AND ca.id = cp.alias_id
WHERE t.company_id = $1 AND t.id = ANY($2) AND t.deleted_at IS NULL
ORDER BY t.id";

pub async fn find_tickets(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<TicketSummary>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as::<_, TicketSummary>(FIND_TICKETS)
        .bind(company_id)
        .bind(ids)
        .fetch_all(pool)
        .await?)
}
