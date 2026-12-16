use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait EncontroDirectory: Send + Sync {
    /// The movements, among `movement_ids`, whose finance operation has a
    /// title with a live encontro de contas.
    async fn with_live_encontro(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError>;
}
