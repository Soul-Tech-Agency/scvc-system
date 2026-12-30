use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{each_row, removal};
use crate::infra::database::corrupt;

const MOVES: &str = "financeiro/movimentos_dos_creditos_de_clientes.csv";

#[derive(FromRow)]
struct MoveRow {
    id: Uuid,
    partner_credit_id: Uuid,
    settlement_id: Option<Uuid>,
    offset_id: Option<Uuid>,
    transaction_id: Option<Uuid>,
    document_ids: Vec<Uuid>,
    amount: i64,
    moved_on: NaiveDate,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    reversed_by: Option<Uuid>,
    reversed_at: Option<DateTime<Utc>>,
    reversal_reason: Option<String>,
}

/// What was used and returned of each customer's credit: the payment it came from, the offset or
/// the entry it made, and the proofs of a return.
pub async fn moves(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do crédito",
        "Id da baixa que virou crédito",
        "Tipo",
        "Id da compensação",
        "Id do lançamento",
        "Ids dos comprovantes da devolução",
        "Valor",
        "Data",
        "Criado por",
        "Criado em",
        "Desfeito por",
        "Desfeito em",
        "Motivo de desfazer",
    ]);
    each_row(
        conn,
        "SELECT m.id, m.partner_credit_id, c.settlement_id, m.offset_id, m.transaction_id,
                m.document_ids, m.amount, m.moved_on, m.created_by, m.created_at, m.reversed_by,
                m.reversed_at, m.reversal_reason
         FROM finance.partner_credit_moves m
         JOIN finance.partner_credits c
           ON c.id = m.partner_credit_id AND c.company_id = m.company_id
         WHERE m.company_id = $1 AND m.id > $2
         ORDER BY m.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &MoveRow| row.id,
        |row: MoveRow| {
            let documents: Vec<String> = row.document_ids.iter().map(Uuid::to_string).collect();
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.partner_credit_id),
                row.settlement_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::text(match row.offset_id {
                    Some(_) => "Uso em uma conta",
                    None => "Devolução a cliente",
                }),
                row.offset_id.map(CsvField::uuid).unwrap_or_default(),
                row.transaction_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::text(documents.join(", ")),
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
