use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::application::queries::planting::{PlantingCost, PlantingYield};

/// The final grams of the colheitas of these safras, of each month with one. `until` is not included.
pub async fn find_harvested_by_month(
    conn: &mut PgConnection,
    company_id: Uuid,
    harvest_ids: &[Uuid],
    from: NaiveDate,
    until: NaiveDate,
) -> Result<Vec<(NaiveDate, i64)>, RepositoryError> {
    Ok(sqlx::query_as(
        "SELECT date_trunc('month', r.harvested_on)::date, SUM(r.final_grams)::bigint
         FROM farming.harvest_records r
         JOIN farming.plantings p ON p.id = r.planting_id AND p.company_id = r.company_id
         WHERE r.company_id = $1 AND p.harvest_id = ANY($2) AND r.deleted_at IS NULL
           AND r.harvested_on >= $3 AND r.harvested_on < $4
         GROUP BY 1
         ORDER BY 1",
    )
    .persistent(false)
    .bind(company_id)
    .bind(harvest_ids)
    .bind(from)
    .bind(until)
    .fetch_all(conn)
    .await?)
}

type PlantingRow = (Uuid, String, Option<String>, i64, i64);

/// The plantios of a safra as the comparison reads them, with the cost of their applications.
pub async fn find_planting_costs(
    conn: &mut PgConnection,
    company_id: Uuid,
    harvest_id: Uuid,
) -> Result<Vec<PlantingCost>, RepositoryError> {
    let rows: Vec<PlantingRow> = sqlx::query_as(
        "SELECT p.id, f.name, property.name, p.planted_area_m2,
                COALESCE((
                  SELECT SUM(i.cost)
                  FROM farming.applications a
                  JOIN farming.application_items i ON i.application_id = a.id
                  WHERE a.company_id = $1 AND a.planting_id = p.id AND a.stock_status = 'posted'
                ), 0)::bigint
         FROM farming.plantings p
         JOIN farming.fields f ON f.id = p.field_id AND f.company_id = p.company_id
         LEFT JOIN farming.properties property
           ON property.id = f.property_id AND property.company_id = f.company_id
         WHERE p.company_id = $1 AND p.harvest_id = $2 AND p.deleted_at IS NULL",
    )
    .persistent(false)
    .bind(company_id)
    .bind(harvest_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(planting_id, field_name, property_name, planted_area_m2, applications)| {
                PlantingCost {
                    planting_id,
                    field_name,
                    property_name,
                    planted_area_m2,
                    applications,
                }
            },
        )
        .collect())
}

/// The plantios of a safra that have a colheita, with their peso final.
pub async fn find_planting_yields(
    conn: &mut PgConnection,
    company_id: Uuid,
    harvest_id: Uuid,
) -> Result<Vec<PlantingYield>, RepositoryError> {
    let rows: Vec<PlantingRow> = sqlx::query_as(
        "SELECT p.id, f.name, property.name, p.planted_area_m2, SUM(r.final_grams)::bigint
         FROM farming.plantings p
         JOIN farming.fields f ON f.id = p.field_id AND f.company_id = p.company_id
         LEFT JOIN farming.properties property
           ON property.id = f.property_id AND property.company_id = f.company_id
         JOIN farming.harvest_records r
           ON r.planting_id = p.id AND r.company_id = p.company_id AND r.deleted_at IS NULL
         WHERE p.company_id = $1 AND p.harvest_id = $2 AND p.deleted_at IS NULL
         GROUP BY p.id, f.name, property.name",
    )
    .persistent(false)
    .bind(company_id)
    .bind(harvest_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(planting_id, field_name, property_name, planted_area_m2, final_grams)| {
                PlantingYield {
                    planting_id,
                    field_name,
                    property_name,
                    planted_area_m2,
                    final_grams,
                }
            },
        )
        .collect())
}
