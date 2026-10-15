use async_trait::async_trait;
use shared_kernel::RepositoryError;

use crate::enterprise::value_objects::month::Month;

#[async_trait]
pub trait PartitionRepository: Send + Sync {
    async fn ensure(&self, months: &[Month]) -> Result<usize, RepositoryError>;
}
