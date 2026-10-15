use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::stock_directory::StockDirectory;

type BalanceKey = (Uuid, Uuid, Option<Uuid>, Option<Uuid>);

#[derive(Default)]
pub struct FakeStockDirectory {
    balances: Mutex<HashMap<BalanceKey, i64>>,
}

impl FakeStockDirectory {
    pub fn set(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
    ) {
        self.balances
            .lock()
            .unwrap()
            .insert((company_id, product_id, owner_id, harvest_id), quantity);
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
}
