use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::Outcome;
use crate::enterprise::entities::BoardPrice;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BoardPriceFilter {
    pub(crate) product_id: Option<Uuid>,
    pub(crate) from: Option<DateTime<Utc>>,
    pub(crate) to: Option<DateTime<Utc>>,
    pub(crate) in_effect_at: Option<DateTime<Utc>>,
}

#[async_trait]
pub(crate) trait BoardPriceRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<BoardPrice>, RepositoryError>;
    async fn in_effect(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<Option<BoardPrice>, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        filter: &BoardPriceFilter,
        page: &PageRequest,
    ) -> Result<Page<BoardPrice>, RepositoryError>;
    async fn remove(
        &self,
        board_price: &BoardPrice,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
}
