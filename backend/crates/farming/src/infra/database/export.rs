use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;

const PROPERTIES: &str = "lavoura/propriedades.csv";
const FIELDS: &str = "lavoura/talhoes.csv";
const PLANTINGS: &str = "lavoura/plantios.csv";

pub async fn export_company(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let has_data: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM farming.properties WHERE company_id = $1)
             OR EXISTS (SELECT 1 FROM farming.fields WHERE company_id = $1)",
    )
    .bind(company_id)
    .fetch_one(&mut *tx)
    .await?;
    if !has_data {
        tx.commit().await?;
        return Ok(Vec::new());
    }
    let files = vec![
        properties(&mut tx, company_id).await?,
        fields(&mut tx, company_id).await?,
        plantings(&mut tx, company_id).await?,
    ];
    tx.commit().await?;
    Ok(files)
}

fn optional_time(value: Option<DateTime<Utc>>) -> CsvField<'static> {
    value.map(CsvField::date_time).unwrap_or_default()
}

fn hectares(area_m2: i64) -> CsvField<'static> {
    CsvField::text(format!("{},{:04}", area_m2 / 10_000, area_m2 % 10_000))
}

#[derive(sqlx::FromRow)]
struct PropertyRow {
    id: Uuid,
    name: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn properties(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<PropertyRow> = sqlx::query_as(
        "SELECT id, name, created_at, deleted_at FROM farming.properties
         WHERE company_id = $1 ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new(["Id", "Nome", "Criada em", "Removida em"]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(row.name),
            CsvField::date_time(row.created_at),
            optional_time(row.deleted_at),
        ]);
    }
    csv.finish(PROPERTIES).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct FieldRow {
    id: Uuid,
    property_id: Option<Uuid>,
    name: String,
    area_m2: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn fields(conn: &mut PgConnection, company_id: Uuid) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<FieldRow> = sqlx::query_as(
        "SELECT id, property_id, name, area_m2, created_at, deleted_at FROM farming.fields
         WHERE company_id = $1 ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da propriedade",
        "Nome",
        "Área (ha)",
        "Criado em",
        "Removido em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            row.property_id.map(CsvField::uuid).unwrap_or_default(),
            CsvField::text(row.name),
            hectares(row.area_m2),
            CsvField::date_time(row.created_at),
            optional_time(row.deleted_at),
        ]);
    }
    csv.finish(FIELDS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct PlantingRow {
    id: Uuid,
    field_id: Uuid,
    harvest_id: Uuid,
    planted_area_m2: i64,
    planted_on: Option<NaiveDate>,
    cultivar: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn plantings(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<PlantingRow> = sqlx::query_as(
        "SELECT id, field_id, harvest_id, planted_area_m2, planted_on, cultivar, created_at,
                deleted_at
         FROM farming.plantings WHERE company_id = $1 ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id do talhão",
        "Id da safra",
        "Área plantada (ha)",
        "Data do plantio",
        "Cultivar",
        "Criado em",
        "Removido em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.field_id),
            CsvField::uuid(row.harvest_id),
            hectares(row.planted_area_m2),
            row.planted_on.map(CsvField::date).unwrap_or_default(),
            row.cultivar.map(CsvField::text).unwrap_or_default(),
            CsvField::date_time(row.created_at),
            optional_time(row.deleted_at),
        ]);
    }
    csv.finish(PLANTINGS).map_err(corrupt)
}
