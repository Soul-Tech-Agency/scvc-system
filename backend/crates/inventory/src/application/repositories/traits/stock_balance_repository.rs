use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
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
    /// The negative balances this user dismissed ("Estou ciente") are left out.
    pub not_dismissed_by: Option<Uuid>,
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

    /// Hides from this user's notice the company's negative balances he has not
    /// dismissed yet, outside `without_harvests`, and answers how many. None left
    /// writes nothing; a number other than `expected` is a `Conflict`.
    async fn dismiss_negative(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        without_harvests: &[Uuid],
        expected: i64,
        action: &ActionPerformed,
    ) -> Result<i64, RepositoryError>;
}
