use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait StockDirectory: Send + Sync {
    async fn quantity(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
    ) -> Result<i64, UseCaseError>;

    /// The cents of the products used in the harvest without a field application.
    async fn used_outside_fields(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<i64, UseCaseError>;
}
