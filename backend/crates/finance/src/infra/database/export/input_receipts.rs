use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{FIRST_LINE, each_row, removal};
use crate::infra::database::corrupt;

const RECEIPTS: &str = "financeiro/recebimentos_de_insumos.csv";
const ITEMS: &str = "financeiro/itens_dos_recebimentos_de_insumos.csv";
const CLOSINGS: &str = "financeiro/encerramentos_das_compras_de_insumos.csv";

#[derive(FromRow)]
struct ReceiptRow {
    id: Uuid,
    input_purchase_id: Uuid,
    received_on: NaiveDate,
    excess_reason: Option<String>,
    received_by: Uuid,
    created_at: DateTime<Utc>,
    undone_by: Option<Uuid>,
    undone_at: Option<DateTime<Utc>>,
    undo_reason: Option<String>,
}

#[derive(FromRow)]
struct ItemRow {
    input_receipt_id: Uuid,
    input_purchase_id: Uuid,
    line: i16,
    quantity: i64,
    excess: i64,
    cost: i64,
}

#[derive(FromRow)]
struct ClosingRow {
    id: Uuid,
    input_purchase_id: Uuid,
    line: i16,
    quantity: i64,
    cost: i64,
    reason: String,
    closed_by: Uuid,
    closed_at: DateTime<Utc>,
    reopened_by: Option<Uuid>,
    reopened_at: Option<DateTime<Utc>>,
    reopen_reason: Option<String>,
}

/// What came of the input purchases, undone receipts included.
pub async fn receipts(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id da compra de insumos",
        "Data do recebimento",
        "Motivo do que veio a mais",
        "Recebido por",
        "Criado em",
        "Estornado por",
        "Estornado em",
        "Motivo do estorno",
    ]);
    each_row(
        conn,
        "SELECT id, input_purchase_id, received_on, excess_reason, received_by, created_at,
                undone_by, undone_at, undo_reason
         FROM finance.input_receipts
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &ReceiptRow| row.id,
        |row: ReceiptRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.input_purchase_id),
                CsvField::date(row.received_on),
                row.excess_reason.map(CsvField::text).unwrap_or_default(),
                CsvField::uuid(row.received_by),
                CsvField::date_time(row.created_at),
                row.undone_by.map(CsvField::uuid).unwrap_or_default(),
                removal(row.undone_at),
                row.undo_reason.map(CsvField::text).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(RECEIPTS).map_err(corrupt)
}

pub async fn items(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id do recebimento",
        "Id da compra de insumos",
        "Linha",
        "Quantidade (g, mL ou un)",
        "A mais (g, mL ou un)",
        "Custo",
    ]);
    each_row(
        conn,
        "SELECT i.input_receipt_id, i.input_purchase_id, i.line, i.quantity, i.excess, i.cost
         FROM finance.input_receipt_items i
         JOIN finance.input_receipts r ON r.id = i.input_receipt_id
         WHERE r.company_id = $1 AND (i.input_receipt_id, i.line) > ($2, $3)
         ORDER BY i.input_receipt_id, i.line
         LIMIT $4",
        company_id,
        FIRST_LINE,
        |row: &ItemRow| (row.input_receipt_id, row.line),
        |row: ItemRow| {
            csv.row([
                CsvField::uuid(row.input_receipt_id),
                CsvField::uuid(row.input_purchase_id),
                CsvField::integer(i64::from(row.line)),
                CsvField::integer(row.quantity),
                CsvField::integer(row.excess),
                CsvField::money(row.cost),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(ITEMS).map_err(corrupt)
}

/// What of the input purchases will not come, reopened closings included.
pub async fn closings(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id da compra de insumos",
        "Linha",
        "Quantidade (g, mL ou un)",
        "Custo",
        "Motivo",
        "Encerrado por",
        "Encerrado em",
        "Reaberto por",
        "Reaberto em",
        "Motivo da reabertura",
    ]);
    each_row(
        conn,
        "SELECT id, input_purchase_id, line, quantity, cost, reason, closed_by, closed_at,
                reopened_by, reopened_at, reopen_reason
         FROM finance.input_purchase_closings
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &ClosingRow| row.id,
        |row: ClosingRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.input_purchase_id),
                CsvField::integer(i64::from(row.line)),
                CsvField::integer(row.quantity),
                CsvField::money(row.cost),
                CsvField::text(row.reason),
                CsvField::uuid(row.closed_by),
                CsvField::date_time(row.closed_at),
                row.reopened_by.map(CsvField::uuid).unwrap_or_default(),
                removal(row.reopened_at),
                row.reopen_reason.map(CsvField::text).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(CLOSINGS).map_err(corrupt)
}
