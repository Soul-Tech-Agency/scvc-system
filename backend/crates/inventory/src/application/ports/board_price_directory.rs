use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardPriceInEffect {
    pub board_price_id: Uuid,
    pub price_per_sack: i64,
}

#[async_trait]
pub trait BoardPriceDirectory: Send + Sync {
    async fn in_effect(
        &self,
        company_id: Uuid,
        product_ids: &[Uuid],
        at: DateTime<Utc>,
    ) -> Result<HashMap<Uuid, BoardPriceInEffect>, UseCaseError>;
}
