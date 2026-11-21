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
    let _ = (pool, company_id, ids);
    todo!()
}
