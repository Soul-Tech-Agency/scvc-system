use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::scope::{HarvestScope, OwnerScope};
use crate::enterprise::entities::stock_balance::StockBalance;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StockBalanceFilter {
    pub product_id: Option<Uuid>,
    pub owner: OwnerScope,
    pub harvest: HarvestScope,
    pub category: Option<String>,
    pub subcategory: Option<String>,
    pub include_zero: bool,
    pub negative: bool,
    /// The balances of these harvests are left out.
    pub without_harvests: Vec<Uuid>,
}

#[async_trait]
pub trait StockBalanceRepository: Send + Sync {
    async fn list(
        &self,
        company_id: Uuid,
        filter: &StockBalanceFilter,
        page: &PageRequest,
    ) -> Result<Page<StockBalance>, RepositoryError>;

    async fn quantities_by_harvest(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
    ) -> Result<HashMap<Option<Uuid>, i64>, RepositoryError>;
}
