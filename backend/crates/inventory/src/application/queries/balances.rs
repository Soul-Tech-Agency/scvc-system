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
    if keys.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, (Uuid, Option<Uuid>, Option<Uuid>, i64)>(
        "SELECT b.product_id, b.owner_id, b.harvest_id, b.quantity \
         FROM inventory.stock_balances b \
         JOIN UNNEST($2::UUID[], $3::UUID[], $4::UUID[]) AS k(product_id, owner_id, harvest_id) \
           ON b.product_id = k.product_id \
          AND b.owner_id IS NOT DISTINCT FROM k.owner_id \
          AND b.harvest_id IS NOT DISTINCT FROM k.harvest_id \
         WHERE b.company_id = $1",
    )
    .bind(company_id)
    .bind(keys.iter().map(|k| k.product_id).collect::<Vec<_>>())
    .bind(keys.iter().map(|k| k.owner_id).collect::<Vec<_>>())
    .bind(keys.iter().map(|k| k.harvest_id).collect::<Vec<_>>())
    .fetch_all(pool)
    .await?;
    let mut balances: HashMap<BalanceKey, i64> = keys.iter().map(|k| (*k, 0)).collect();
    for (product_id, owner_id, harvest_id, quantity) in rows {
        balances.insert(
            BalanceKey {
                product_id,
                owner_id,
                harvest_id,
            },
            quantity,
        );
    }
    Ok(balances)
}

pub async fn owner_has_stock(
    pool: &PgPool,
    company_id: Uuid,
    owner_id: Uuid,
) -> Result<bool, RepositoryError> {
    let exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM inventory.stock_balances \
         WHERE company_id = $1 AND owner_id = $2 AND quantity <> 0)",
    )
    .bind(company_id)
    .bind(owner_id)
    .fetch_one(pool)
    .await?;
    Ok(exists)
}
