use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{each_row, kilograms, labels};
use crate::enterprise::value_objects::company_withdrawal_status::CompanyWithdrawalStatus;
use crate::enterprise::value_objects::withdrawal_purpose::WithdrawalPurpose;
use crate::infra::database::corrupt;

const COMPANY_WITHDRAWALS: &str = "financeiro/retiradas_da_companhia.csv";

#[derive(FromRow)]
struct CompanyWithdrawalRow {
    id: Uuid,
    movement_id: Uuid,
    ticket_id: Option<Uuid>,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    quantity: i64,
    withdrawn_on: NaiveDate,
    status: String,
    purpose: Option<String>,
    reason: Option<String>,
    recipient_id: Option<Uuid>,
    answered_by: Option<Uuid>,
    answered_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

/// The company's grain that left without a buyer, without its cost: an export has no figure that
/// needs a report's permission.
pub async fn withdrawals(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do movimento",
        "Id do ticket",
        "Id do produto",
        "Id da safra",
        "Quantidade (kg)",
        "Data da saída",
        "Situação",
        "Para quê",
        "Motivo",
        "Id de quem recebeu",
        "Respondido por",
        "Respondido em",
        "Criada em",
    ]);
    each_row(
        conn,
        "SELECT id, movement_id, ticket_id, product_id, harvest_id, quantity, withdrawn_on, status,
                purpose, reason, recipient_id, answered_by, answered_at, created_at
         FROM finance.company_withdrawals
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &CompanyWithdrawalRow| row.id,
        |row: CompanyWithdrawalRow| {
            let status: CompanyWithdrawalStatus = row.status.parse().map_err(corrupt)?;
            let purpose = row
                .purpose
                .as_deref()
                .map(str::parse::<WithdrawalPurpose>)
                .transpose()
                .map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.movement_id),
                row.ticket_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::uuid(row.product_id),
                row.harvest_id.map(CsvField::uuid).unwrap_or_default(),
                kilograms(row.quantity),
                CsvField::date(row.withdrawn_on),
                CsvField::text(labels::company_withdrawal_status(status)),
                purpose
                    .map(|purpose| CsvField::text(labels::withdrawal_purpose(purpose)))
                    .unwrap_or_default(),
                row.reason.map(CsvField::text).unwrap_or_default(),
                row.recipient_id.map(CsvField::uuid).unwrap_or_default(),
                row.answered_by.map(CsvField::uuid).unwrap_or_default(),
                row.answered_at.map(CsvField::date_time).unwrap_or_default(),
                CsvField::date_time(row.created_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(COMPANY_WITHDRAWALS).map_err(corrupt)
}
