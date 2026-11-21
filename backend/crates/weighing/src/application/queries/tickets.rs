use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketSummary {
    pub id: Uuid,
    pub direction: String,
    pub net_weight_kg: i32,
    pub carrier_id: Option<Uuid>,
    pub tractor_plate: Option<String>,
    pub trailer_plates: Vec<String>,
    pub second_weighing_at: DateTime<Utc>,
}

pub async fn find_tickets(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<TicketSummary>, RepositoryError> {
    let _ = (pool, company_id, ids);
    todo!()
}
