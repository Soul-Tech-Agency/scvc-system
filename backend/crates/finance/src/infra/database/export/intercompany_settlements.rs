use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use shared_kernel::{DomainError, RepositoryError};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{each_row, removal};
use crate::infra::database::corrupt;

const CSV: &str = "financeiro/acertos_entre_companhias.csv";

#[derive(FromRow)]
struct Row {
    id: Uuid,
    kind: String,
    record_id: Uuid,
    other_company_name: String,
    settled_on: NaiveDate,
    amount: i64,
    reason: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    reversal_reason: Option<String>,
}

fn kind_label(kind: &str) -> Result<&'static str, RepositoryError> {
    Ok(match kind {
        "payment" => "Pagamento",
        "not_charged" => "Não cobrado",
        "offset" => "Encontro de contas",
        _ => {
            return Err(corrupt(DomainError::Invalid {
                field: "kind",
                message: "O tipo do acerto é inválido.".to_string(),
            }));
        }
    })
}

/// The balances closed in two companies at once (ADR 0042, SOC-22): only this company's own
/// record, and the other company by its name.
pub async fn settlements(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Tipo",
        "Outra companhia",
        "Data",
        "Valor",
        "Motivo",
        "Id da baixa",
        "Id da compensação",
        "Criado em",
        "Estornado em",
        "Motivo do estorno",
    ]);
    each_row(
        conn,
        "SELECT s.id, s.kind,
                CASE WHEN side.initiator THEN s.initiator_record_id
                     ELSE s.counterpart_record_id END AS record_id,
                CASE WHEN side.initiator THEN s.counterpart_company_name
                     ELSE s.initiator_company_name END AS other_company_name,
                s.settled_on, s.amount, s.reason, s.created_at, s.deleted_at, s.reversal_reason
         FROM finance.intercompany_settlements s
         CROSS JOIN LATERAL (
           SELECT s.initiator_company_id IS NOT DISTINCT FROM $1 AS initiator) side
         WHERE (s.initiator_company_id = $1 OR s.counterpart_company_id = $1) AND s.id > $2
         ORDER BY s.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &Row| row.id,
        |row: Row| {
            let (settlement, offset) = if row.kind == "payment" {
                (CsvField::uuid(row.record_id), CsvField::default())
            } else {
                (CsvField::default(), CsvField::uuid(row.record_id))
            };
            csv.row([
                CsvField::uuid(row.id),
                CsvField::text(kind_label(&row.kind)?),
                CsvField::text(row.other_company_name),
                CsvField::date(row.settled_on),
                CsvField::money(row.amount),
                CsvField::text(row.reason),
                settlement,
                offset,
                CsvField::date_time(row.created_at),
                removal(row.deleted_at),
                row.reversal_reason.map(CsvField::text).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(CSV).map_err(corrupt)
}
