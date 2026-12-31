use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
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
    /// The balances of these harvests are left out, except the company's own below zero.
    pub without_harvests: Vec<Uuid>,
    /// The negative balances this user dismissed ("Estou ciente") are left out,
    /// until they are at least twice as negative as then.
    pub not_dismissed_by: Option<Uuid>,
}

/// A negative balance as the person saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeenBalance {
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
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

    /// Hides from this user's notice the balances of `seen` (each key once) that are
    /// still negative, outside `without_harvests` (the company's own in any), and that he
    /// does not hide yet, and answers how many. Each keeps the quantity seen, or the current
    /// one when it is nearer to zero. None left writes nothing.
    async fn dismiss_negative(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        without_harvests: &[Uuid],
        seen: &[SeenBalance],
        action: ActionPerformed,
    ) -> Result<i64, RepositoryError>;
    /// The partner's grain of the crop, summed per harvest; a harvest without a balance is absent.
    async fn partner_grain_by_harvest(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        crop: Crop,
        harvest_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, RepositoryError>;
}
