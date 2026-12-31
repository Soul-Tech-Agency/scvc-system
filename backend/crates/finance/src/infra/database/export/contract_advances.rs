use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{each_row, removal};
use crate::infra::database::corrupt;

const ADVANCES: &str = "financeiro/adiantamentos_dos_contratos.csv";
const MOVES: &str = "financeiro/movimentos_dos_adiantamentos.csv";

#[derive(FromRow)]
struct AdvanceRow {
    id: Uuid,
    contract_id: Uuid,
    transaction_id: Uuid,
    linked: bool,
    amount: i64,
    paid_on: NaiveDate,
    notes: Option<String>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    reversed_by: Option<Uuid>,
    reversed_at: Option<DateTime<Utc>>,
    reversal_reason: Option<String>,
}

#[derive(FromRow)]
struct MoveRow {
    id: Uuid,
    contract_advance_id: Uuid,
    offset_id: Option<Uuid>,
    transaction_id: Option<Uuid>,
    amount: i64,
    moved_on: NaiveDate,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    reversed_by: Option<Uuid>,
    reversed_at: Option<DateTime<Utc>>,
    reversal_reason: Option<String>,
}

/// The advances of the contracts and the entry of each, reversed ones included.
pub async fn advances(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do contrato",
        "Id do lançamento",
        "Lançamento já existente",
        "Valor",
        "Data",
        "Observação",
        "Criado por",
        "Criado em",
        "Estornado por",
        "Estornado em",
        "Motivo do estorno",
    ]);
    each_row(
        conn,
        "SELECT a.id, a.contract_id, a.transaction_id, a.linked, a.amount,
                t.occurred_on AS paid_on, a.notes, a.created_by, a.created_at, a.reversed_by,
                a.reversed_at, a.reversal_reason
         FROM finance.contract_advances a
         JOIN finance.transactions t ON t.id = a.transaction_id AND t.company_id = a.company_id
         WHERE a.company_id = $1 AND a.id > $2
         ORDER BY a.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &AdvanceRow| row.id,
        |row: AdvanceRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.contract_id),
                CsvField::uuid(row.transaction_id),
                CsvField::boolean(row.linked),
                CsvField::money(row.amount),
                CsvField::date(row.paid_on),
                row.notes.map(CsvField::text).unwrap_or_default(),
                CsvField::uuid(row.created_by),
                CsvField::date_time(row.created_at),
                row.reversed_by.map(CsvField::uuid).unwrap_or_default(),
                removal(row.reversed_at),
                row.reversal_reason.map(CsvField::text).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(ADVANCES).map_err(corrupt)
}

/// What was deducted from the bills and what was given back of each advance.
pub async fn moves(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do adiantamento",
        "Tipo",
        "Id da compensação",
        "Id do lançamento",
        "Valor",
        "Data",
        "Criado por",
        "Criado em",
        "Estornado por",
        "Estornado em",
        "Motivo do estorno",
    ]);
    each_row(
        conn,
        "SELECT id, contract_advance_id, offset_id, transaction_id, amount, moved_on, created_by,
                created_at, reversed_by, reversed_at, reversal_reason
         FROM finance.contract_advance_moves
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &MoveRow| row.id,
        |row: MoveRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.contract_advance_id),
                CsvField::text(match row.offset_id {
                    Some(_) => "Abatimento em uma conta",
                    None => "Devolução",
                }),
                row.offset_id.map(CsvField::uuid).unwrap_or_default(),
                row.transaction_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::money(row.amount),
                CsvField::date(row.moved_on),
                CsvField::uuid(row.created_by),
                CsvField::date_time(row.created_at),
                row.reversed_by.map(CsvField::uuid).unwrap_or_default(),
                removal(row.reversed_at),
                row.reversal_reason.map(CsvField::text).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(MOVES).map_err(corrupt)
}
