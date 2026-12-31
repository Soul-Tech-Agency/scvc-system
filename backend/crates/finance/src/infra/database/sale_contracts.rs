use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct SaleContractSummary {
    pub movement_id: Uuid,
    pub number: Option<String>,
    pub harvest_id: Uuid,
}

/// The contracts of the sale in force each movement created, in the order it delivers to them, for
/// `inventory`'s `SaleDirectory` (#175). A movement without a sale, or whose sale is in none, is
/// absent.
pub async fn find_sale_contracts_by_movement(
    pool: &PgPool,
    company_id: Uuid,
    movement_ids: &[Uuid],
) -> Result<Vec<SaleContractSummary>, RepositoryError> {
    if movement_ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(
        "SELECT s.movement_id, c.number, c.harvest_id
         FROM finance.sales s
         JOIN finance.sale_allocations a
           ON a.company_id = s.company_id AND a.sale_id = s.id AND a.ended_at IS NULL
         JOIN finance.contracts c ON c.id = a.contract_id AND c.company_id = a.company_id
         WHERE s.company_id = $1 AND s.movement_id = ANY($2)
           AND s.status NOT IN ('canceled', 'reverted')
         ORDER BY s.movement_id, a.position",
    )
    .bind(company_id)
    .bind(movement_ids)
    .fetch_all(pool)
    .await?)
}
