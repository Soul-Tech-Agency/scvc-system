use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::StockBalance;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StockBalanceFilter {
    pub(crate) product_id: Option<Uuid>,
    pub(crate) owner_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) category: Option<String>,
    pub(crate) subcategory: Option<String>,
    pub(crate) own_stock: bool,
    pub(crate) include_hidden: bool,
    pub(crate) negative: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GrainStock {
    pub(crate) product_id: Uuid,
    pub(crate) product_name: String,
    pub(crate) total: i64,
    pub(crate) own: i64,
    pub(crate) partners: i64,
    pub(crate) partners_owing: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct StockTotals {
    pub(crate) quantity: i64,
    pub(crate) value: i64,
    pub(crate) count: i64,
}

#[async_trait]
pub(crate) trait StockBalanceRepository: Send + Sync {
    async fn list(
        &self,
        company_id: Uuid,
        filter: &StockBalanceFilter,
        page: &PageRequest,
    ) -> Result<Page<StockBalance>, RepositoryError>;
    async fn totals(
        &self,
        company_id: Uuid,
        filter: &StockBalanceFilter,
    ) -> Result<StockTotals, RepositoryError>;
    async fn summarize_grain(&self, company_id: Uuid) -> Result<Vec<GrainStock>, RepositoryError>;
}
