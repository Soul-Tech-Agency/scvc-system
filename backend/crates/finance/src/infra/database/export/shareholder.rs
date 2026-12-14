use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::each_row;
use crate::infra::database::corrupt;

const REFERENCE_PRICES: &str = "financeiro/socios_precos_de_referencia.csv";
const BILL_MARKS: &str = "financeiro/socios_contas_pagas_em_nome.csv";

#[derive(FromRow)]
struct PriceRow {
    id: Uuid,
    partner_id: Uuid,
    product_id: Uuid,
    price_per_sack: i64,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

pub async fn reference_prices(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do sócio",
        "Id do produto",
        "Preço por saca",
        "Definido por",
        "Definido em",
    ]);
    each_row(
        conn,
        "SELECT id, partner_id, product_id, price_per_sack, created_by, created_at
         FROM finance.shareholder_reference_prices
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &PriceRow| row.id,
        |row: PriceRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.partner_id),
                CsvField::uuid(row.product_id),
                CsvField::money(row.price_per_sack),
                CsvField::uuid(row.created_by),
                CsvField::date_time(row.created_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(REFERENCE_PRICES).map_err(corrupt)
}

#[derive(FromRow)]
struct MarkRow {
    id: Uuid,
    title_id: Uuid,
    partner_id: Uuid,
    marked_by: Uuid,
    marked_at: DateTime<Utc>,
    unmarked_by: Option<Uuid>,
    unmarked_at: Option<DateTime<Utc>>,
    unmark_reason: Option<String>,
}

pub async fn bill_marks(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id da conta",
        "Id do sócio",
        "Marcada por",
        "Marcada em",
        "Desmarcada por",
        "Desmarcada em",
        "Motivo para desmarcar",
    ]);
    each_row(
        conn,
        "SELECT id, title_id, partner_id, marked_by, marked_at, unmarked_by, unmarked_at,
                unmark_reason
         FROM finance.shareholder_bill_marks
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &MarkRow| row.id,
        |row: MarkRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.title_id),
                CsvField::uuid(row.partner_id),
                CsvField::uuid(row.marked_by),
                CsvField::date_time(row.marked_at),
                row.unmarked_by.map(CsvField::uuid).unwrap_or_default(),
                row.unmarked_at.map(CsvField::date_time).unwrap_or_default(),
                row.unmark_reason.map(CsvField::text).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(BILL_MARKS).map_err(corrupt)
}
