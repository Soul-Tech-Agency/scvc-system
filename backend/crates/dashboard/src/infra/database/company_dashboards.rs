use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::queries::company_dashboard::CompanyDashboard;

pub async fn find_company_dashboards(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<CompanyDashboard>, RepositoryError> {
    let rows: Vec<(Uuid, serde_json::Value, DateTime<Utc>)> = sqlx::query_as(
        "SELECT user_id, layout, updated_at FROM dashboard.dashboards
         WHERE company_id = $1
         ORDER BY user_id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(user_id, layout, updated_at)| CompanyDashboard {
            user_id,
            layout,
            updated_at,
        })
        .collect())
}
