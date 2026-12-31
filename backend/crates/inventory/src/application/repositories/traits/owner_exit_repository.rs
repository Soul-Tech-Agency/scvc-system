use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::enterprise::value_objects::period::Period;

/// The grain that one posting of a ticket, out of however many harvests, or one exit typed by hand
/// took out of an owner's balance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerExit {
    pub occurred_at: DateTime<Utc>,
    pub product_name: String,
    pub ticket_id: Option<Uuid>,
    /// Grams, positive.
    pub quantity: i64,
    pub undone: bool,
}

#[async_trait]
pub trait OwnerExitRepository: Send + Sync {
    /// The newest first, the undone ones among them.
    async fn list(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        period: &Period,
        limit: u8,
    ) -> Result<Vec<OwnerExit>, RepositoryError>;

    /// How many registered since then, whatever their day, were not undone.
    async fn count_since(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<i64, RepositoryError>;
}
