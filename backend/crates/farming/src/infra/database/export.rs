use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;

const PROPERTIES: &str = "lavoura/propriedades.csv";
const FIELDS: &str = "lavoura/talhoes.csv";
const PLANTINGS: &str = "lavoura/plantios.csv";
const APPLICATIONS: &str = "lavoura/aplicacoes.csv";
const APPLICATION_ITEMS: &str = "lavoura/itens_das_aplicacoes.csv";
const HARVEST_RECORDS: &str = "lavoura/colheitas.csv";
const MACHINES: &str = "lavoura/maquinas.csv";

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
             OR EXISTS (SELECT 1 FROM farming.fields WHERE company_id = $1)
             OR EXISTS (SELECT 1 FROM farming.machines WHERE company_id = $1)",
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
        applications(&mut tx, company_id).await?,
        application_items(&mut tx, company_id).await?,
        harvest_records(&mut tx, company_id).await?,
        machines(&mut tx, company_id).await?,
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

fn stock_status_label(status: &str) -> &'static str {
    match status {
        "requested" => "Aguardando o estoque",
        "posted" => "Lançada no estoque",
        "rejected" => "Recusada pelo estoque",
        "reversal_requested" => "Cancelando no estoque",
        "canceled" => "Cancelada",
        _ => "",
    }
}

fn operation_label(operation: &str) -> &'static str {
    match operation {
        "planting" => "Plantio",
        "fertilizing" => "Adubação",
        "spraying" => "Pulverização",
        "fueling" => "Abastecimento",
        "other" => "Outra",
        _ => "",
    }
}

fn area_unit_label(unit: &str) -> &'static str {
    match unit {
        "hectare" => "ha",
        "alqueire_paulista" => "alq. paulista",
        "alqueire_mineiro" => "alq. mineiro",
        _ => "",
    }
}

#[derive(sqlx::FromRow)]
struct ApplicationRow {
    id: Uuid,
    planting_id: Uuid,
    started_on: NaiveDate,
    ended_on: Option<NaiveDate>,
    applied_area_m2: i64,
    area_per_pump_m2: Option<i64>,
    operation: Option<String>,
    notes: Option<String>,
    stock_status: String,
    stock_rejection: Option<String>,
    created_at: DateTime<Utc>,
    machine_id: Option<Uuid>,
}

async fn applications(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ApplicationRow> = sqlx::query_as(
        "SELECT id, planting_id, started_on, ended_on, applied_area_m2, area_per_pump_m2,
                operation, notes, stock_status, stock_rejection, created_at, machine_id
         FROM farming.applications WHERE company_id = $1 ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id do plantio",
        "Data inicial",
        "Data final",
        "Área aplicada (ha)",
        "Área por bomba (ha)",
        "Operação",
        "Observação",
        "Situação no estoque",
        "Código da recusa",
        "Criada em",
        "Id da máquina",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.planting_id),
            CsvField::date(row.started_on),
            row.ended_on.map(CsvField::date).unwrap_or_default(),
            hectares(row.applied_area_m2),
            row.area_per_pump_m2.map(hectares).unwrap_or_default(),
            row.operation
                .as_deref()
                .map(|operation| CsvField::text(operation_label(operation)))
                .unwrap_or_default(),
            row.notes.map(CsvField::text).unwrap_or_default(),
            CsvField::text(stock_status_label(&row.stock_status)),
            row.stock_rejection.map(CsvField::text).unwrap_or_default(),
            CsvField::date_time(row.created_at),
            row.machine_id.map(CsvField::uuid).unwrap_or_default(),
        ]);
    }
    csv.finish(APPLICATIONS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct ApplicationItemRow {
    application_id: Uuid,
    product_id: Uuid,
    dose_per_area: i64,
    dose_area_unit: String,
    quantity: i64,
    movement_id: Option<Uuid>,
    cost: Option<i64>,
}

async fn application_items(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ApplicationItemRow> = sqlx::query_as(
        "SELECT i.application_id, i.product_id, i.dose_per_area, i.dose_area_unit, i.quantity,
                i.movement_id, i.cost
         FROM farming.application_items i
         JOIN farming.applications a ON a.id = i.application_id
         WHERE a.company_id = $1 ORDER BY a.created_at, a.id, i.position",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id da aplicação",
        "Id do produto",
        "Dose por área",
        "Unidade de área da dose",
        "Quantidade",
        "Id do movimento",
        "Custo",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.application_id),
            CsvField::uuid(row.product_id),
            CsvField::integer(row.dose_per_area),
            CsvField::text(area_unit_label(&row.dose_area_unit)),
            CsvField::integer(row.quantity),
            row.movement_id.map(CsvField::uuid).unwrap_or_default(),
            row.cost.map(CsvField::money).unwrap_or_default(),
        ]);
    }
    csv.finish(APPLICATION_ITEMS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct HarvestRecordRow {
    id: Uuid,
    planting_id: Uuid,
    harvested_on: NaiveDate,
    net_grams: i64,
    final_grams: i64,
    destination_id: Option<Uuid>,
    ticket_code: Option<String>,
    notes: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    ticket_id: Option<Uuid>,
}

async fn harvest_records(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<HarvestRecordRow> = sqlx::query_as(
        "SELECT id, planting_id, harvested_on, net_grams, final_grams, destination_id,
                ticket_code, notes, created_at, deleted_at, ticket_id
         FROM farming.harvest_records WHERE company_id = $1 ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id do plantio",
        "Data da colheita",
        "Peso líquido (kg)",
        "Peso final (kg)",
        "Id do destino",
        "Código do ticket",
        "Observação",
        "Criada em",
        "Removida em",
        "Id do ticket na cerealista",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.planting_id),
            CsvField::date(row.harvested_on),
            CsvField::quantity(row.net_grams, 3),
            CsvField::quantity(row.final_grams, 3),
            row.destination_id.map(CsvField::uuid).unwrap_or_default(),
            row.ticket_code.map(CsvField::text).unwrap_or_default(),
            row.notes.map(CsvField::text).unwrap_or_default(),
            CsvField::date_time(row.created_at),
            optional_time(row.deleted_at),
            row.ticket_id.map(CsvField::uuid).unwrap_or_default(),
        ]);
    }
    csv.finish(HARVEST_RECORDS).map_err(corrupt)
}

fn machine_kind_label(kind: &str) -> &'static str {
    match kind {
        "tractor" => "Trator",
        "harvester" => "Colheitadeira",
        "sprayer" => "Pulverizador",
        "planter" => "Plantadeira",
        "truck" => "Caminhão",
        "other" => "Outra",
        _ => "",
    }
}

#[derive(sqlx::FromRow)]
struct MachineRow {
    id: Uuid,
    name: String,
    kind: String,
    identification: Option<String>,
    active: bool,
    created_at: DateTime<Utc>,
}

async fn machines(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<MachineRow> = sqlx::query_as(
        "SELECT id, name, kind, identification, active, created_at FROM farming.machines
         WHERE company_id = $1 ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Nome",
        "Tipo",
        "Placa ou número de série",
        "Ativa",
        "Criada em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(row.name),
            CsvField::text(machine_kind_label(&row.kind)),
            row.identification.map(CsvField::text).unwrap_or_default(),
            CsvField::text(if row.active { "Sim" } else { "Não" }),
            CsvField::date_time(row.created_at),
        ]);
    }
    csv.finish(MACHINES).map_err(corrupt)
}
