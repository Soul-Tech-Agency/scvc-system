use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::evaluation_sources::SourceCall;
use super::stock_figures::ThirdPartyGrain;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TitlesTotals {
    pub receivable_open: i128,
    pub payable_open: i128,
    pub receivable_overdue: i128,
    pub payable_overdue: i128,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpenContracts {
    pub to_deliver: i128,
    pub to_receive: i128,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Traded {
    pub quantity: i128,
    pub priced_quantity: i128,
    pub priced_value: i128,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Position {
    pub bought: Traded,
    pub sold: Traded,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReceivingCapacity {
    pub total: Option<i128>,
    pub per_product: HashMap<Uuid, i128>,
    pub missing_board_prices: Vec<Uuid>,
}

pub type ByHarvest<V> = HashMap<Uuid, HashMap<Uuid, V>>;

#[async_trait]
pub trait FinanceFigures: Send {
    async fn account_balance(
        &mut self,
        call: SourceCall,
        account_id: Option<Uuid>,
    ) -> Result<Option<i128>, UseCaseError>;

    async fn titles_totals(
        &mut self,
        call: SourceCall,
        due_until: Option<NaiveDate>,
        today: NaiveDate,
    ) -> Result<TitlesTotals, UseCaseError>;

    async fn open_contracts(
        &mut self,
        call: SourceCall,
        harvest_ids: &[Uuid],
        product_ids: &[Uuid],
    ) -> Result<ByHarvest<OpenContracts>, UseCaseError>;

    async fn unsigned_contracts(&mut self, call: SourceCall) -> Result<i64, UseCaseError>;

    async fn positions(
        &mut self,
        call: SourceCall,
        harvest_ids: &[Uuid],
        product_ids: &[Uuid],
    ) -> Result<ByHarvest<Position>, UseCaseError>;

    async fn shareholder_ids(&mut self, call: SourceCall) -> Result<HashSet<Uuid>, UseCaseError>;

    async fn receiving_capacity(
        &mut self,
        call: SourceCall,
        third_party_grain: &[ThirdPartyGrain],
    ) -> Result<ReceivingCapacity, UseCaseError>;

    async fn board_prices(
        &mut self,
        call: SourceCall,
        product_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, UseCaseError>;
}
