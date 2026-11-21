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
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, (Uuid, String, String, Option<String>, String)>(
        "SELECT id, name, category, subcategory, unit FROM inventory.products \
         WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL ORDER BY id",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, category, subcategory, unit)| ProductSummary {
            id,
            name,
            category,
            subcategory,
            unit,
        })
        .collect())
}
