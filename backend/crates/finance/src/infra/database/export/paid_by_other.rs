use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{each_row, removal};
use crate::infra::database::corrupt;

const LABELS: &str = "financeiro/cartoes_de_outras_pessoas.csv";
const USES: &str = "financeiro/pagos_com_cartao_de_outra_pessoa.csv";
const REIMBURSEMENTS: &str = "financeiro/contas_a_reembolsar.csv";

#[derive(FromRow)]
struct LabelRow {
    id: Uuid,
    name: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub async fn labels(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new(["Id", "Nome", "Criado em", "Removido em"]);
    each_row(
        conn,
        "SELECT id, name, created_at, deleted_at FROM finance.card_labels
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &LabelRow| row.id,
        |row: LabelRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::text(row.name),
                CsvField::date_time(row.created_at),
                removal(row.deleted_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(LABELS).map_err(corrupt)
}

#[derive(FromRow)]
struct UseRow {
    offset_id: Uuid,
    label_id: Uuid,
}

pub async fn uses(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new(["Id da compensação", "Id do cartão de outra pessoa"]);
    each_row(
        conn,
        "SELECT offset_id, label_id FROM finance.offset_card_labels
         WHERE company_id = $1 AND offset_id > $2
         ORDER BY offset_id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &UseRow| row.offset_id,
        |row: UseRow| {
            csv.row([CsvField::uuid(row.offset_id), CsvField::uuid(row.label_id)]);
            Ok(())
        },
    )
    .await?;
    csv.finish(USES).map_err(corrupt)
}

#[derive(FromRow)]
struct ReimbursementRow {
    id: Uuid,
    title_id: Uuid,
    installment_number: i16,
    partner_id: Uuid,
    paid_on: NaiveDate,
    created_at: DateTime<Utc>,
    undone_at: Option<DateTime<Utc>>,
}

pub async fn reimbursements(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do título",
        "Número da parcela",
        "Id do parceiro a reembolsar",
        "Pago em",
        "Criado em",
        "Desfeito em",
    ]);
    each_row(
        conn,
        "SELECT id, title_id, installment_number, partner_id, paid_on, created_at, undone_at
         FROM finance.title_reimbursements
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &ReimbursementRow| row.id,
        |row: ReimbursementRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.title_id),
                CsvField::integer(i64::from(row.installment_number)),
                CsvField::uuid(row.partner_id),
                CsvField::date(row.paid_on),
                CsvField::date_time(row.created_at),
                removal(row.undone_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(REIMBURSEMENTS).map_err(corrupt)
}
