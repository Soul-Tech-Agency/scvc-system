use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::stock_directory::{GrainBalance, StockDirectory};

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

    async fn grain_balances(
        &self,
        company_id: Uuid,
        harvest_id: Option<Uuid>,
    ) -> Result<Vec<GrainBalance>, UseCaseError> {
        Ok(self
            .balances
            .lock()
            .unwrap()
            .iter()
            .filter(|((company, _, _, harvest), quantity)| {
                *company == company_id
                    && **quantity != 0
                    && harvest_id.is_none_or(|id| *harvest == Some(id))
            })
            .map(
                |(&(_, product_id, owner_id, harvest_id), &quantity)| GrainBalance {
                    product_id,
                    owner_id,
                    harvest_id,
                    quantity,
                },
            )
            .collect())
    }
}
