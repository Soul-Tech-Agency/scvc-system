use std::collections::HashMap;

use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BalanceKey {
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
}

pub async fn find_balances(
    pool: &PgPool,
    company_id: Uuid,
    keys: &[BalanceKey],
) -> Result<HashMap<BalanceKey, i64>, RepositoryError> {
    let _ = (pool, company_id, keys);
    todo!()
}
