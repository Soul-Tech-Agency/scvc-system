use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::scale::Scale;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AutoReversalVolume {
    pub tickets: i64,
    pub days_with_tickets: i64,
    pub used_last_24h: i64,
}

/// Every method except `manual` reads and writes only the physical scales
/// (`kind = 'scale'`): the company's manual scale (ADR 0049 D3) is never
/// found through them.
#[async_trait]
pub trait ScaleRepository: Send + Sync {
    async fn manual(&self, company_id: Uuid) -> Result<Option<Scale>, RepositoryError>;

    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Scale>, RepositoryError>;

    async fn find_any(&self, company_id: Uuid, id: Uuid) -> Result<Option<Scale>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Scale>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Scale>, RepositoryError>;

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn last_tickets(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DateTime<Utc>>, RepositoryError>;

    async fn has_tickets(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError>;

    /// Per scale: its tickets (removed ones included) by `second_weighing_at`
    /// in the 30 days before `now` and the days with tickets among them
    /// (America/Sao_Paulo), and its automatic reversals in the 24 hours
    /// before `now`.
    async fn auto_reversal_volumes(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        now: DateTime<Utc>,
    ) -> Result<HashMap<Uuid, AutoReversalVolume>, RepositoryError>;

    async fn set_auto_reversal(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn register(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(&self, scale: &Scale, action: &ActionPerformed) -> Result<(), RepositoryError>;

    async fn purge(&self, scale: &Scale, action: &ActionPerformed) -> Result<(), RepositoryError>;
}
