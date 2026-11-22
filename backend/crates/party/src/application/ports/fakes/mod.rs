use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::stock_directory::StockDirectory;

#[derive(Default)]
pub(crate) struct FakeStockDirectory {
    holders: Mutex<HashSet<(Uuid, Uuid)>>,
}

impl FakeStockDirectory {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn hold(&self, company_id: Uuid, partner_id: Uuid) {
        self.holders
            .lock()
            .unwrap()
            .insert((company_id, partner_id));
    }
}

#[async_trait]
impl StockDirectory for FakeStockDirectory {
    async fn owner_has_stock(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        Ok(self
            .holders
            .lock()
            .unwrap()
            .contains(&(company_id, partner_id)))
    }
}
