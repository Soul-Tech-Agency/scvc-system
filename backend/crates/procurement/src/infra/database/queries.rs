use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::queries::purchase_request::PurchaseRequestSummary;
use crate::enterprise::value_objects::request_number::RequestNumber;

pub async fn find_purchase_requests(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<PurchaseRequestSummary>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<(Uuid, i32, i32, String, String, i64)> = sqlx::query_as(
        "SELECT id, year, sequence, status, item, version FROM procurement.purchase_requests
         WHERE company_id = $1 AND id = ANY($2)
         ORDER BY year, sequence",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|(id, year, sequence, status, item, version)| {
            Ok(PurchaseRequestSummary {
                id,
                number: RequestNumber::new(year, sequence)
                    .map_err(corrupt)?
                    .to_string(),
                status,
                item,
                version,
            })
        })
        .collect()
}
