use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketInfo {
    pub id: Uuid,
    pub plates: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TicketVehicles {
    pub tractor_plate: Option<String>,
    pub trailer_plates: Vec<String>,
}

impl TicketVehicles {
    pub fn from_plates(plates: Vec<String>) -> Self {
        let mut plates = plates.into_iter();
        Self {
            tractor_plate: plates.next(),
            trailer_plates: plates.collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeighedTicket {
    pub id: Uuid,
    pub code: String,
    pub inbound: bool,
    pub weighed_at: DateTime<Utc>,
    pub final_weight_grams: Option<i64>,
}

#[async_trait]
pub trait TicketDirectory: Send + Sync {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<TicketInfo>, UseCaseError>;

    /// The ticket as it is now; none when it was removed or is not the company's.
    async fn weighed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<WeighedTicket>, UseCaseError>;

    /// Whether the ticket puts its load in the stock, now or later: not one removed, of an exit,
    /// undone in the stock, or that never goes there. This default can't tell the last two, and
    /// counts them as putting it.
    async fn puts_in_stock(&self, company_id: Uuid, id: Uuid) -> Result<bool, UseCaseError> {
        let ticket = self.weighed(company_id, id).await?;
        Ok(ticket.is_some_and(|ticket| ticket.inbound))
    }

    async fn vehicles(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TicketVehicles>, UseCaseError> {
        Ok(self
            .find(company_id, &[id])
            .await?
            .into_iter()
            .next()
            .map(|ticket| TicketVehicles::from_plates(ticket.plates)))
    }
}
