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
