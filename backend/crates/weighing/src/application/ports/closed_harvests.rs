use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarvestRef {
    pub id: Uuid,
    pub name: String,
}

#[async_trait]
pub trait ClosedHarvests: Send + Sync {
    /// With a `harvest_id`, that harvest when it has a closing in force;
    /// without, the first harvest of the product's crop whose period holds
    /// `on` (a date in Brasília time) and that has a closing in force.
    async fn closed(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        on: NaiveDate,
    ) -> Result<Option<HarvestRef>, UseCaseError>;

    /// The harvest with a closing in force that already counted the ticket's load, whatever the
    /// ticket's date. A closing reopened since counts it only while its surplus stands.
    async fn counting(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Option<HarvestRef>, UseCaseError>;
}
