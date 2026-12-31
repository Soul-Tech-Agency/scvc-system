use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{each_row, labels};
use crate::infra::database::corrupt;

const REVERSALS: &str = "financeiro/estornos_das_comissoes.csv";
const PAYMENTS: &str = "financeiro/comissoes_das_baixas.csv";
const DEBITS: &str = "financeiro/debitos_dos_corretores.csv";
const DEBIT_EVENTS: &str = "financeiro/historico_dos_debitos_dos_corretores.csv";

#[derive(FromRow)]
struct ReversalRow {
    id: Uuid,
    commission_id: Uuid,
    amount: i64,
    reason_code: String,
    reason: String,
    reversed_on: NaiveDate,
    created_by: Option<Uuid>,
    created_at: DateTime<Utc>,
    offset_id: Option<Uuid>,
    had_payment: Option<bool>,
}

pub async fn reversals(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id da comissão",
        "Valor estornado",
        "Código do motivo",
        "Motivo",
        "Estornada em",
        "Criado por",
        "Criado em",
        "Id do Não cobrado",
        "Já tinha algo pago",
    ]);
    each_row(
        conn,
        "SELECT id, commission_id, amount, reason_code, reason, reversed_on, created_by, created_at,
                offset_id, had_payment
         FROM finance.commission_reversals
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &ReversalRow| row.id,
        |row: ReversalRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.commission_id),
                CsvField::money(row.amount),
                CsvField::text(row.reason_code),
                CsvField::text(row.reason),
                CsvField::date(row.reversed_on),
                row.created_by.map(CsvField::uuid).unwrap_or_default(),
                CsvField::date_time(row.created_at),
                row.offset_id.map(CsvField::uuid).unwrap_or_default(),
                row.had_payment.map(CsvField::boolean).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(REVERSALS).map_err(corrupt)
}

#[derive(FromRow)]
struct DebitRow {
    id: Uuid,
    broker_id: Uuid,
    brokerage_id: Uuid,
    commission_id: Uuid,
    commission_reversal_id: Uuid,
    amount: i64,
    created_at: DateTime<Utc>,
}

pub async fn broker_debits(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do corretor",
        "Id da corretagem",
        "Id da comissão",
        "Id do estorno",
        "Valor já pago",
        "Criado em",
    ]);
    each_row(
        conn,
        "SELECT id, broker_id, brokerage_id, commission_id, commission_reversal_id, amount,
                created_at
         FROM finance.broker_debit_proposals
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &DebitRow| row.id,
        |row: DebitRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.broker_id),
                CsvField::uuid(row.brokerage_id),
                CsvField::uuid(row.commission_id),
                CsvField::uuid(row.commission_reversal_id),
                CsvField::money(row.amount),
                CsvField::date_time(row.created_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(DEBITS).map_err(corrupt)
}

#[derive(FromRow)]
struct DebitEventRow {
    id: Uuid,
    proposal_id: Uuid,
    seq: i16,
    kind: String,
    cause: Option<String>,
    amount: i64,
    title_id: Option<Uuid>,
    reason: Option<String>,
    created_by: Option<Uuid>,
    created_at: DateTime<Utc>,
}

pub async fn broker_debit_events(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do débito",
        "Ordem",
        "Mudança",
        "Causa",
        "Valor depois da mudança",
        "Id da conta a receber",
        "Motivo",
        "Criado por",
        "Criado em",
    ]);
    each_row(
        conn,
        "SELECT id, proposal_id, seq, kind, cause, amount, title_id, reason, created_by, created_at
         FROM finance.broker_debit_events
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &DebitEventRow| row.id,
        |row: DebitEventRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.proposal_id),
                CsvField::integer(i64::from(row.seq)),
                CsvField::text(labels::broker_debit_event(
                    row.kind.parse().map_err(corrupt)?,
                )),
                match row.cause {
                    Some(cause) => {
                        CsvField::text(labels::broker_debit_cause(cause.parse().map_err(corrupt)?))
                    }
                    None => CsvField::empty(),
                },
                CsvField::money(row.amount),
                row.title_id.map(CsvField::uuid).unwrap_or_default(),
                row.reason.map(CsvField::text).unwrap_or_default(),
                row.created_by.map(CsvField::uuid).unwrap_or_default(),
                CsvField::date_time(row.created_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(DEBIT_EVENTS).map_err(corrupt)
}

#[derive(FromRow)]
struct PaymentRow {
    settlement_id: Uuid,
    commission_id: Uuid,
    amount: i64,
}

pub async fn payments(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new(["Id da baixa", "Id da comissão", "Valor"]);
    let rows: Vec<PaymentRow> = sqlx::query_as(
        "SELECT settlement_id, commission_id, amount
         FROM finance.settlement_commissions
         WHERE company_id = $1
         ORDER BY settlement_id, commission_id",
    )
    .bind(company_id)
    .fetch_all(conn)
    .await?;
    for row in rows {
        csv.row([
            CsvField::uuid(row.settlement_id),
            CsvField::uuid(row.commission_id),
            CsvField::money(row.amount),
        ]);
    }
    csv.finish(PAYMENTS).map_err(corrupt)
}
