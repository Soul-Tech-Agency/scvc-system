use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::value_objects::open_ticket::OpenTicket;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTicketEntry {
    pub scale_id: Uuid,
    pub scale_name: String,
    pub reported_at: DateTime<Utc>,
    pub ticket: OpenTicket,
}

/// Tickets the scales have not finished, a mirror of each scale kept apart from the tickets.
#[async_trait]
pub trait OpenTicketRepository: Send + Sync {
    /// Replaces the whole list of the scale and notes when it reported. `false` when the scale is not there any more.
    async fn replace(
        &self,
        company_id: Uuid,
        scale_id: Uuid,
        tickets: &[OpenTicket],
        reported_at: DateTime<Utc>,
    ) -> Result<bool, RepositoryError>;

    /// The ones reported after `reported_after`, without those already registered as tickets and
    /// those of removed scales, the first to weigh first.
    async fn list(
        &self,
        company_id: Uuid,
        scale_id: Option<Uuid>,
        reported_after: DateTime<Utc>,
        page: &PageRequest,
    ) -> Result<Page<OpenTicketEntry>, RepositoryError>;

    /// The latest report of the company's scales, an empty list included. `None` when none of
    /// those not removed ever reported.
    async fn last_reported_at(
        &self,
        company_id: Uuid,
        scale_id: Option<Uuid>,
    ) -> Result<Option<DateTime<Utc>>, RepositoryError>;
}
