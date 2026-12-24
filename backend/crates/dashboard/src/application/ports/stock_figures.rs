use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::evaluation_sources::SourceCall;
use crate::enterprise::value_objects::formula::StockOwner;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThirdPartyGrain {
    pub product_id: Uuid,
    pub owner_id: Uuid,
    pub quantity: i64,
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

    async fn negative_balances(&mut self, call: SourceCall) -> Result<i64, UseCaseError>;

    async fn third_party_grain(
        &mut self,
        call: SourceCall,
    ) -> Result<Vec<ThirdPartyGrain>, UseCaseError>;
}
