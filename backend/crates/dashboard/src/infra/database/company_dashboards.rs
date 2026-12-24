use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::queries::company_dashboard::CompanyDashboard;

const PER_PAGE: u32 = 200;

pub async fn find_company_dashboards(
    pool: &PgPool,
    company_id: Uuid,
    page: u32,
) -> Result<(Vec<CompanyDashboard>, bool), RepositoryError> {
    let rows: Vec<(Uuid, serde_json::Value, DateTime<Utc>)> = sqlx::query_as(
        "SELECT user_id, layout, updated_at FROM dashboard.dashboards
         WHERE company_id = $1
         ORDER BY user_id
         LIMIT $2 OFFSET $3",
    )
    .bind(company_id)
    .bind(i64::from(PER_PAGE) + 1)
    .bind(i64::from(page.saturating_sub(1)) * i64::from(PER_PAGE))
    .fetch_all(pool)
    .await?;
    let has_more = rows.len() > PER_PAGE as usize;
    let dashboards = rows
        .into_iter()
        .take(PER_PAGE as usize)
        .map(|(user_id, layout, updated_at)| CompanyDashboard {
            user_id,
            layout,
            updated_at,
        })
        .collect();
    Ok((dashboards, has_more))
}
