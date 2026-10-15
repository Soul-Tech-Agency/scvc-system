use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::queries::ticket::TicketSummary;

#[derive(sqlx::FromRow)]
struct TicketSummaryRow {
    id: Uuid,
    scale_code: String,
    direction: String,
    net_weight_kg: i32,
    carrier_id: Option<Uuid>,
    tractor_plate: Option<String>,
    trailer_plates: Vec<String>,
    second_weighing_at: DateTime<Utc>,
}

pub async fn find_tickets(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<TicketSummary>, RepositoryError> {
    let rows: Vec<TicketSummaryRow> = sqlx::query_as(
        "SELECT t.id, t.scale_code, t.direction, t.net_weight_kg, a.partner_id AS carrier_id, t.tractor_plate,
                t.trailer_plates, t.second_weighing_at
         FROM weighing.tickets t
         LEFT JOIN weighing.ticket_participants p
           ON p.ticket_id = t.id AND p.partner_type = 'carrier'
         LEFT JOIN weighing.participant_aliases a ON a.id = p.alias_id
         WHERE t.company_id = $1 AND t.id = ANY($2) AND t.deleted_at IS NULL",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| TicketSummary {
            id: row.id,
            scale_code: row.scale_code,
            direction: row.direction,
            net_weight_kg: row.net_weight_kg,
            carrier_id: row.carrier_id,
            tractor_plate: row.tractor_plate,
            trailer_plates: row.trailer_plates,
            second_weighing_at: row.second_weighing_at,
        })
        .collect())
}
