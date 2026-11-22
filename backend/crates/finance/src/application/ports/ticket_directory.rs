use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketInfo {
    pub id: Uuid,
    pub direction: String,
    pub net_weight_kg: i32,
    pub carrier_id: Option<Uuid>,
    pub second_weighing_at: DateTime<Utc>,
}

#[async_trait]
pub trait TicketDirectory: Send + Sync {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<TicketInfo>, UseCaseError>;
}
