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

type ProductRow = (Uuid, String, String, Option<String>, String, bool);

macro_rules! select_products {
    ($filter:literal) => {
        concat!(
            "SELECT id, name, category, subcategory, unit, deleted_at IS NOT NULL FROM inventory.products \
             WHERE company_id = $1 AND id = ANY($2)",
            $filter,
            " ORDER BY id"
        )
    };
}

const FIND_PRODUCTS: &str = select_products!(" AND deleted_at IS NULL");
const FIND_PRODUCTS_INCLUDING_REMOVED: &str = select_products!("");

pub async fn find_products(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<ProductSummary>, RepositoryError> {
    Ok(query(pool, FIND_PRODUCTS, company_id, ids)
        .await?
        .into_iter()
        .map(|(summary, _)| summary)
        .collect())
}

pub async fn find_products_including_removed(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<(ProductSummary, bool)>, RepositoryError> {
    query(pool, FIND_PRODUCTS_INCLUDING_REMOVED, company_id, ids).await
}

async fn query(
    pool: &PgPool,
    sql: &'static str,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<(ProductSummary, bool)>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, ProductRow>(sql)
        .bind(company_id)
        .bind(ids)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, category, subcategory, unit, removed)| {
            (
                ProductSummary {
                    id,
                    name,
                    category,
                    subcategory,
                    unit,
                },
                removed,
            )
        })
        .collect())
}
