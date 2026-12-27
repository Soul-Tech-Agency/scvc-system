use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::evaluation_sources::SourceCall;
use super::finance_figures::MonthAmount;
use crate::enterprise::value_objects::formula::StockOwner;
use crate::enterprise::value_objects::month_window::MonthWindow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThirdPartyGrain {
    pub product_id: Uuid,
    pub owner_id: Uuid,
    pub quantity: i64,
}

/// What the company itself has of a grain in one harvest, or in none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrainStock {
    pub product_id: Uuid,
    pub product: String,
    pub harvest: Option<(Uuid, String)>,
    pub quantity: i128,
}

#[async_trait]
pub trait StockFigures: Send {
    async fn stock(
        &mut self,
        call: SourceCall,
        harvest_id: Option<Uuid>,
        owner: StockOwner,
        left_out: &[Uuid],
        product_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i128>, UseCaseError>;

    /// Without those of `closed_harvest_ids`.
    async fn negative_balances(
        &mut self,
        call: SourceCall,
        closed_harvest_ids: &[Uuid],
    ) -> Result<i64, UseCaseError>;

    async fn third_party_grain(
        &mut self,
        call: SourceCall,
    ) -> Result<Vec<ThirdPartyGrain>, UseCaseError>;

    /// The company's own stock just before each of `ends`, in their order; of every harvest and
    /// of none when `harvest_id` is `None`.
    async fn own_stock_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        ends: &[DateTime<Utc>],
    ) -> Result<Vec<i128>, UseCaseError>;

    /// The same of the partners, each balance above zero, without those in `left_out`.
    async fn third_party_stock_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        ends: &[DateTime<Utc>],
        left_out: &[Uuid],
    ) -> Result<Vec<i128>, UseCaseError>;

    async fn grain_stock(&mut self, call: SourceCall) -> Result<Vec<GrainStock>, UseCaseError>;

    /// The grams lost from the company's own stock.
    async fn losses_by_month(
        &mut self,
        call: SourceCall,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        window: MonthWindow,
    ) -> Result<Vec<MonthAmount>, UseCaseError>;

    /// Those of these movements that were reversed.
    async fn reversed_movements(
        &mut self,
        call: SourceCall,
        movement_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, UseCaseError>;
}
