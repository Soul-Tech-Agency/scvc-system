use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::board_price::BoardPrice;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Day {
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoardPriceFilter {
    pub product_id: Option<Uuid>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub in_effect_at: Option<DateTime<Utc>>,
    pub in_effect_on: Option<Day>,
}

#[async_trait]
pub trait BoardPriceRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<BoardPrice>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<BoardPrice>, RepositoryError>;

    async fn in_effect_at(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        moment: DateTime<Utc>,
    ) -> Result<Option<BoardPrice>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &BoardPriceFilter,
        page: &PageRequest,
    ) -> Result<Page<BoardPrice>, RepositoryError>;

    async fn exists_at(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        effective_at: DateTime<Utc>,
    ) -> Result<bool, RepositoryError>;

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError>;
}
