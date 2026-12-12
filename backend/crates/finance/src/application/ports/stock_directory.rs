use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrainBalance {
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
}

#[async_trait]
pub trait StockDirectory: Send + Sync {
    async fn quantity(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
    ) -> Result<i64, UseCaseError>;

    async fn grain_balances(
        &self,
        company_id: Uuid,
        harvest_id: Option<Uuid>,
    ) -> Result<Vec<GrainBalance>, UseCaseError>;

    async fn negative_grain_balances(
        &self,
        company_id: Uuid,
        owner_ids: &[Uuid],
    ) -> Result<Vec<GrainBalance>, UseCaseError>;

    async fn is_reversed(&self, company_id: Uuid, movement_id: Uuid) -> Result<bool, UseCaseError>;
}
