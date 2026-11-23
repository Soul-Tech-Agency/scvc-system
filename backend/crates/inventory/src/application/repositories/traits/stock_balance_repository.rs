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

#[async_trait]
pub(crate) trait StockBalanceRepository: Send + Sync {
    async fn list(
        &self,
        company_id: Uuid,
        filter: &StockBalanceFilter,
        page: &PageRequest,
    ) -> Result<Page<StockBalance>, RepositoryError>;
}
