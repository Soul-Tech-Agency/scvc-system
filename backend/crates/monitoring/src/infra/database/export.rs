use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;

const CAMERAS: &str = "cameras/cameras.csv";

type CameraRow = (
    Uuid,
    String,
    Option<String>,
    i16,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
);

pub async fn export_company(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let rows: Vec<CameraRow> = sqlx::query_as(
        "SELECT id, name, location, retention_days, created_at, deleted_at
         FROM monitoring.cameras WHERE company_id = $1
         ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let mut csv = CsvWriter::new([
        "Id",
        "Nome",
        "Local",
        "Retenção em dias",
        "Criada em",
        "Removida em",
    ]);
    for (id, name, location, retention_days, created_at, deleted_at) in &rows {
        csv.row([
            CsvField::uuid(*id),
            CsvField::text(name.as_str()),
            location
                .as_deref()
                .map_or_else(CsvField::empty, CsvField::text),
            CsvField::integer(i64::from(*retention_days)),
            CsvField::date_time_seconds(*created_at),
            deleted_at.map_or_else(CsvField::empty, CsvField::date_time_seconds),
        ]);
    }
    Ok(vec![csv.finish(CAMERAS).map_err(corrupt)?])
}
