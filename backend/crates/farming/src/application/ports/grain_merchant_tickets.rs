use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// A grain merchant linked to the farm, with the farm's own partner record in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedMerchant {
    pub company_id: Uuid,
    pub name: String,
    pub partner_id: Uuid,
    pub partner_removed: bool,
    /// That record no longer has the farm's document: its tickets are no longer the farm's.
    pub document_mismatch: bool,
}

/// An inbound ticket of the farm's own grain that is in the grain merchant's stock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerchantTicket {
    pub id: Uuid,
    pub code: String,
    pub product_name: Option<String>,
    pub weighed_at: DateTime<Utc>,
    pub net_grams: i64,
    pub final_grams: i64,
}

impl MerchantTicket {
    pub fn weighed_on(&self) -> NaiveDate {
        self.weighed_at.with_timezone(&Sao_Paulo).date_naive()
    }
}

#[async_trait]
pub trait GrainMerchantTickets: Send + Sync {
    async fn linked_to(&self, farm_id: Uuid) -> Result<Vec<LinkedMerchant>, UseCaseError>;

    /// Whether the user is a member of the grain merchant who reads its tickets.
    async fn allows(&self, merchant_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError>;

    /// The farm's tickets weighed in the period, both days included, newest first.
    async fn search(
        &self,
        merchant: &LinkedMerchant,
        from: NaiveDate,
        to: NaiveDate,
        limit: u8,
    ) -> Result<Vec<MerchantTicket>, UseCaseError>;

    async fn find(
        &self,
        merchant: &LinkedMerchant,
        ids: &[Uuid],
    ) -> Result<Vec<MerchantTicket>, UseCaseError>;
}
