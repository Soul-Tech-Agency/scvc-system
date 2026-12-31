use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::application::repositories::traits::old_exit_repository::{
    OldExitRepository, OldExitStock,
};

#[derive(Default)]
pub struct FakeOldExitRepository {
    stocks: HashMap<Uuid, OldExitStock>,
}

impl FakeOldExitRepository {
    pub fn with(mut self, company_id: Uuid, stock: OldExitStock) -> Self {
        self.stocks.insert(company_id, stock);
        self
    }
}

#[async_trait]
impl OldExitRepository for FakeOldExitRepository {
    async fn stock(&self, company_id: Uuid) -> Result<OldExitStock, RepositoryError> {
        Ok(self.stocks.get(&company_id).cloned().unwrap_or_default())
    }
}
