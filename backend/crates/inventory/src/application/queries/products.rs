use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductSummary {
    pub id: Uuid,
    pub name: String,
    pub category: String,
    pub subcategory: Option<String>,
    pub unit: String,
}

pub async fn find_products(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<ProductSummary>, RepositoryError> {
    let _ = (pool, company_id, ids);
    todo!()
}
