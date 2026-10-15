use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::scale::Scale;

#[async_trait]
pub trait ScaleRepository: Send + Sync {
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

    async fn register(
        &self,
        scale: &Scale,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(&self, scale: &Scale, action: &ActionPerformed) -> Result<(), RepositoryError>;

    async fn purge(&self, scale: &Scale, action: &ActionPerformed) -> Result<(), RepositoryError>;
}
