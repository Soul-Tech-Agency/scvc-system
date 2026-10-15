use std::collections::BTreeSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::RepositoryError;

use crate::application::repositories::traits::partition_repository::PartitionRepository;
use crate::enterprise::value_objects::month::Month;

#[derive(Default)]
pub struct FakePartitionRepository {
    months: Mutex<BTreeSet<Month>>,
}

impl FakePartitionRepository {
    pub fn months(&self) -> Vec<Month> {
        self.months.lock().unwrap().iter().copied().collect()
    }
}

#[async_trait]
impl PartitionRepository for FakePartitionRepository {
    async fn ensure(&self, months: &[Month]) -> Result<usize, RepositoryError> {
        let mut existing = self.months.lock().unwrap();
        Ok(months
            .iter()
            .filter(|month| existing.insert(**month))
            .count()
            * 2)
    }
}
