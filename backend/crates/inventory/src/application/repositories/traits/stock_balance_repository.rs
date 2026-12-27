use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::scope::{HarvestScope, OwnerScope};
use crate::enterprise::entities::stock_balance::StockBalance;
use crate::enterprise::value_objects::crop::Crop;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StockBalanceFilter {
    pub product_id: Option<Uuid>,
    pub owner: OwnerScope,
    pub harvest: HarvestScope,
    pub category: Option<String>,
    pub subcategory: Option<String>,
    pub include_zero: bool,
    pub negative: bool,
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

    /// The partner's grain of the crop, summed per harvest; a harvest without a balance is absent.
    async fn partner_grain_by_harvest(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        crop: Crop,
        harvest_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, RepositoryError>;
}
