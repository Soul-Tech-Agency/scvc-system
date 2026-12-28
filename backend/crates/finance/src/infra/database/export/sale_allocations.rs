use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{each_row, kilograms};
use crate::infra::database::corrupt;

const ALLOCATIONS: &str = "financeiro/alocacoes_das_vendas.csv";
const LEGACY_LINKS: &str = "financeiro/vinculos_legados_alocacoes_das_vendas.csv";

fn end_reason_label(text: &str) -> &'static str {
    match text {
        "replaced" => "Substituída",
        "corrected" => "Corrigida",
        _ => "",
    }
}

fn uuid(value: Option<Uuid>) -> CsvField<'static> {
    value.map(CsvField::uuid).unwrap_or_default()
}

#[derive(FromRow)]
struct AllocationRow {
    id: Uuid,
    sale_id: Uuid,
    contract_id: Uuid,
    quantity: i64,
    position: i16,
    created_at: DateTime<Utc>,
    created_by: Option<Uuid>,
    ended_at: Option<DateTime<Utc>>,
    ended_by: Option<Uuid>,
    end_reason: Option<String>,
    correction_note: Option<String>,
}

pub async fn allocations(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id da venda",
        "Id do contrato",
        "Quantidade (kg)",
        "Posição",
        "Criada em",
        "Criada por",
        "Encerrada em",
        "Encerrada por",
        "Motivo do encerramento",
        "Nota da correção",
    ]);
    each_row(
        conn,
        "SELECT id, sale_id, contract_id, quantity, position, created_at, created_by,
                ended_at, ended_by, end_reason, correction_note
         FROM finance.sale_allocations
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &AllocationRow| row.id,
        |row: AllocationRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.sale_id),
                CsvField::uuid(row.contract_id),
                kilograms(row.quantity),
                CsvField::integer(i64::from(row.position)),
                CsvField::date_time(row.created_at),
                uuid(row.created_by),
                row.ended_at.map(CsvField::date_time).unwrap_or_default(),
                uuid(row.ended_by),
                row.end_reason
                    .map(|reason| CsvField::text(end_reason_label(&reason)))
                    .unwrap_or_default(),
                row.correction_note.map(CsvField::text).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(ALLOCATIONS).map_err(corrupt)
}

#[derive(FromRow)]
struct LegacyLinkRow {
    id: Uuid,
    allocation_id: Uuid,
    sale_id: Uuid,
    title_id: Option<Uuid>,
    commission_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

pub async fn legacy_links(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id da alocação",
        "Id da venda",
        "Id da conta",
        "Id da comissão",
        "Criado em",
    ]);
    each_row(
        conn,
        "SELECT id, allocation_id, sale_id, title_id, commission_id, created_at
         FROM finance.sale_allocation_legacy_links
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &LegacyLinkRow| row.id,
        |row: LegacyLinkRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.allocation_id),
                CsvField::uuid(row.sale_id),
                uuid(row.title_id),
                uuid(row.commission_id),
                CsvField::date_time(row.created_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(LEGACY_LINKS).map_err(corrupt)
}
