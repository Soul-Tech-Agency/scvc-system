use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::stock_directory::StockDirectory;

type Key = (Uuid, Uuid, Option<Uuid>, Option<Uuid>);

#[derive(Default)]
pub struct FakeStockDirectory {
    balances: Mutex<HashMap<Key, i64>>,
    outside_fields: Mutex<HashMap<(Uuid, Uuid), i64>>,
}

impl FakeStockDirectory {
    pub fn set(&self, company_id: Uuid, product_id: Uuid, quantity: i64) {
        self.balances
            .lock()
            .unwrap()
            .insert((company_id, product_id, None, None), quantity);
    }

    pub fn use_outside_fields(&self, company_id: Uuid, harvest_id: Uuid, cost: i64) {
        self.outside_fields
            .lock()
            .unwrap()
            .insert((company_id, harvest_id), cost);
    }
}

#[async_trait]
impl StockDirectory for FakeStockDirectory {
    async fn quantity(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
    ) -> Result<i64, UseCaseError> {
        Ok(self
            .balances
            .lock()
            .unwrap()
            .get(&(company_id, product_id, owner_id, harvest_id))
            .copied()
            .unwrap_or(0))
    }

    async fn used_outside_fields(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<i64, UseCaseError> {
        Ok(self
            .outside_fields
            .lock()
            .unwrap()
            .get(&(company_id, harvest_id))
            .copied()
            .unwrap_or(0))
    }
}
