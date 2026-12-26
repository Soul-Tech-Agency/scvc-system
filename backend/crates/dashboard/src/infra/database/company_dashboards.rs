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

/// How many saved cards of each member name each account, in a formula or in a chart. A card
/// this version can't read counts too.
pub async fn find_cards_naming_accounts(
    pool: &PgPool,
    company_id: Uuid,
    account_ids: &[Uuid],
) -> Result<Vec<(Uuid, Uuid, i64)>, RepositoryError> {
    Ok(sqlx::query_as(
        "SELECT d.user_id, a.id, count(*)
         FROM dashboard.dashboards d
         CROSS JOIN unnest($2::uuid[]) a (id)
         CROSS JOIN LATERAL jsonb_path_query(
           d.layout, '$.cards[*] ? (exists(@.**.account_id ? (@ == $id)))',
           jsonb_build_object('id', a.id::text)) card
         WHERE d.company_id = $1
         GROUP BY d.user_id, a.id
         ORDER BY d.user_id, a.id",
    )
    .bind(company_id)
    .bind(account_ids)
    .fetch_all(pool)
    .await?)
}
