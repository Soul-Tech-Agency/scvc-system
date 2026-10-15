use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::value_objects::ticket_direction::TicketDirection;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketInfo {
    pub id: Uuid,
    pub scale_code: String,
    pub direction: TicketDirection,
    pub net_weight_kg: i64,
    pub carrier_id: Option<Uuid>,
    pub second_weighing_at: DateTime<Utc>,
}

#[async_trait]
pub trait TicketDirectory: Send + Sync {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<TicketInfo>, UseCaseError>;
}
