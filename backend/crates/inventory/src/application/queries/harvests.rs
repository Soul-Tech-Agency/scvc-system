use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarvestSummary {
    pub id: Uuid,
    pub name: String,
    pub crop: String,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
}

pub async fn find_harvests(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<HarvestSummary>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, (Uuid, String, String, NaiveDate, NaiveDate)>(
        "SELECT id, name, crop, starts_on, ends_on FROM inventory.harvests \
         WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL ORDER BY id",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, crop, starts_on, ends_on)| HarvestSummary {
            id,
            name,
            crop,
            starts_on,
            ends_on,
        })
        .collect())
}
