use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboundTotal {
    pub product_id: Uuid,
    pub final_kg: i64,
    pub final_kg_with_moisture: i64,
}

#[async_trait]
pub trait TicketDirectory: Send + Sync {
    async fn inbound_totals(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<InboundTotal>, UseCaseError>;
}
