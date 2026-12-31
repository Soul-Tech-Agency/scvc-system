use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::queries::machine::MachineSummary;
use crate::application::queries::planting::PlantingSummary;

pub async fn find_plantings(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<PlantingSummary>, RepositoryError> {
    let rows: Vec<(Uuid, Uuid, String, Option<String>, Uuid, bool)> = sqlx::query_as(
        "SELECT pl.id, pl.field_id, f.name, p.name, pl.harvest_id, pl.deleted_at IS NOT NULL
         FROM farming.plantings pl
         JOIN farming.fields f ON f.id = pl.field_id AND f.company_id = pl.company_id
         LEFT JOIN farming.properties p ON p.id = f.property_id AND p.company_id = f.company_id
         WHERE pl.company_id = $1 AND pl.id = ANY($2)",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(id, field_id, field_name, property_name, harvest_id, removed)| PlantingSummary {
                id,
                field_id,
                field_name,
                property_name,
                harvest_id,
                removed,
            },
        )
        .collect())
}

pub async fn find_machines(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<MachineSummary>, RepositoryError> {
    let rows: Vec<(Uuid, String, bool)> = sqlx::query_as(
        "SELECT id, name, active FROM farming.machines WHERE company_id = $1 AND id = ANY($2)",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|(id, name, active)| MachineSummary { id, name, active })
        .collect())
}
