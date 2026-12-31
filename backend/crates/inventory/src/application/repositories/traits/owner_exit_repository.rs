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

/// What of a product left and was not undone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerExitTotal {
    pub product_name: String,
    /// Grams, positive.
    pub quantity: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnerExits {
    /// The newest first, the undone ones among them, up to the limit.
    pub newest: Vec<OwnerExit>,
    /// Of the whole period, past the limit too, by the product's name.
    pub totals: Vec<OwnerExitTotal>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OwnerExitCount {
    /// Registered since the moment asked, whatever their day, and not undone.
    pub recent: i64,
    /// Registered at any time and not undone.
    pub standing: i64,
}

#[async_trait]
pub trait OwnerExitRepository: Send + Sync {
    async fn in_period(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        period: &Period,
        limit: u8,
    ) -> Result<OwnerExits, RepositoryError>;

    async fn count(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<OwnerExitCount, RepositoryError>;
}
