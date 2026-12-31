use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use shared_kernel::{DomainError, RepositoryError};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use super::each_row;
use crate::enterprise::value_objects::calendar::format_month;
use crate::infra::database::corrupt;

const STATEMENTS: &str = "financeiro/extratos.csv";
const LINES: &str = "financeiro/linhas_dos_extratos.csv";
const MATCHES: &str = "financeiro/conciliacoes.csv";
const ACCOUNT_CLOSES: &str = "financeiro/fechamentos_das_contas.csv";
const MONTH_CLOSES: &str = "financeiro/fechamentos_dos_meses.csv";
const MONTH_MARKS: &str = "financeiro/alteracoes_apos_o_fechamento.csv";
const FIRST_FILE_PAGE: u32 = 1;

type FileSnapshots = HashMap<Uuid, Arc<[Uuid]>>;

static FILE_SNAPSHOTS: LazyLock<Mutex<FileSnapshots>> = LazyLock::new(Mutex::default);

fn file_snapshots() -> MutexGuard<'static, FileSnapshots> {
    FILE_SNAPSHOTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

pub fn file_path(statement_id: Uuid) -> String {
    format!("financeiro/extratos/{statement_id}.ofx")
}

fn unknown(field: &'static str, value: &str) -> RepositoryError {
    corrupt(DomainError::Invalid {
        field,
        message: format!("Valor desconhecido: {value}"),
    })
}

fn optional_text(value: Option<String>) -> CsvField<'static> {
    value.map(CsvField::text).unwrap_or_default()
}

fn optional_uuid(value: Option<Uuid>) -> CsvField<'static> {
    value.map(CsvField::uuid).unwrap_or_default()
}

fn optional_date_time(value: Option<DateTime<Utc>>) -> CsvField<'static> {
    value.map(CsvField::date_time).unwrap_or_default()
}

fn optional_hash(value: Option<Vec<u8>>) -> CsvField<'static> {
    value
        .map(|hash| CsvField::text(hex::encode(hash)))
        .unwrap_or_default()
}

fn compared_source(value: &str) -> Result<&'static str, RepositoryError> {
    match value {
        "ledger" => Ok("Saldo do extrato"),
        "typed" => Ok("Saldo informado"),
        "counted" => Ok("Saldo contado"),
        "bill" => Ok("Total da fatura"),
        other => Err(unknown("compared_source", other)),
    }
}

fn account_reopen_cause(value: Option<&str>) -> Result<&'static str, RepositoryError> {
    match value {
        None => Ok(""),
        Some("account") => Ok("Reabertura da conta"),
        Some("earlier_account") => Ok("Reabertura de mês anterior da conta"),
        Some(other) => Err(unknown("reopen_cause", other)),
    }
}

fn month_close_cause(value: &str) -> Result<&'static str, RepositoryError> {
    match value {
        "last_account" => Ok("Última conta fechada"),
        "manual" => Ok("Fechar mês"),
        other => Err(unknown("close_cause", other)),
    }
}

fn month_reopen_cause(value: Option<&str>) -> Result<&'static str, RepositoryError> {
    match value {
        None => Ok(""),
        Some("account_reopen") => Ok("Reabertura de conta"),
        Some("month_reopen") => Ok("Reabrir mês"),
        Some(other) => Err(unknown("reopen_cause", other)),
    }
}

fn match_side(value: &str) -> Result<&'static str, RepositoryError> {
    match value {
        "line" => Ok("Extrato"),
        "transaction" => Ok("Sistema"),
        other => Err(unknown("side", other)),
    }
}

pub async fn csvs(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    Ok(vec![
        statements(conn, company_id).await?,
        lines(conn, company_id).await?,
        matches(conn, company_id).await?,
        account_closes(conn, company_id).await?,
        month_closes(conn, company_id).await?,
        month_marks(conn, company_id).await?,
    ])
}

#[derive(FromRow)]
struct StatementRow {
    id: Uuid,
    account_id: Uuid,
    month: NaiveDate,
    format: String,
    period_start: NaiveDate,
    period_end: NaiveDate,
    ledger_balance: Option<i64>,
    ledger_balance_on: Option<NaiveDate>,
    typed_balance: Option<i64>,
    typed_by: Option<Uuid>,
    typed_at: Option<DateTime<Utc>>,
    line_count_file: i32,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    retain_until: NaiveDate,
    sha256: Vec<u8>,
    size_bytes: i32,
}

async fn statements(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id da conta",
        "Mês",
        "Formato",
        "Início do período",
        "Fim do período",
        "Saldo do banco",
        "Data do saldo do banco",
        "Saldo informado",
        "Informado por",
        "Informado em",
        "Linhas no arquivo",
        "Enviado por",
        "Enviado em",
        "Guardar até",
        "SHA-256",
        "Tamanho em bytes",
        "Caminho no arquivo",
    ]);
    each_row(
        conn,
        "SELECT s.id, s.account_id, s.month, s.format, s.period_start, s.period_end,
                s.ledger_balance, s.ledger_balance_on, s.typed_balance, s.typed_by, s.typed_at,
                s.line_count_file, s.uploaded_by, s.uploaded_at, s.retain_until,
                f.sha256, f.size_bytes
         FROM finance.bank_statements s
         JOIN finance.bank_statement_files f ON f.company_id = s.company_id AND f.id = s.file_id
         WHERE s.company_id = $1 AND s.id > $2
         ORDER BY s.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &StatementRow| row.id,
        |row: StatementRow| {
            let format = match row.format.as_str() {
                "ofx" => "OFX",
                other => return Err(unknown("format", other)),
            };
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.account_id),
                CsvField::text(format_month(row.month)),
                CsvField::text(format),
                CsvField::date(row.period_start),
                CsvField::date(row.period_end),
                row.ledger_balance.map(CsvField::money).unwrap_or_default(),
                row.ledger_balance_on
                    .map(CsvField::date)
                    .unwrap_or_default(),
                row.typed_balance.map(CsvField::money).unwrap_or_default(),
                optional_uuid(row.typed_by),
                optional_date_time(row.typed_at),
                CsvField::integer(i64::from(row.line_count_file)),
                CsvField::uuid(row.uploaded_by),
                CsvField::date_time(row.uploaded_at),
                CsvField::date(row.retain_until),
                CsvField::text(hex::encode(row.sha256)),
                CsvField::integer(i64::from(row.size_bytes)),
                CsvField::text(file_path(row.id)),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(STATEMENTS).map_err(corrupt)
}

#[derive(FromRow)]
struct LineRow {
    id: Uuid,
    statement_id: Uuid,
    position: i32,
    posted_on: NaiveDate,
    amount: i64,
    fitid: String,
    memo: String,
}

async fn lines(conn: &mut PgConnection, company_id: Uuid) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do extrato",
        "Posição",
        "Data",
        "Valor",
        "Identificador do banco",
        "Histórico",
    ]);
    each_row(
        conn,
        "SELECT id, statement_id, position, posted_on, amount, fitid, memo
         FROM finance.bank_statement_lines
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &LineRow| row.id,
        |row: LineRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.statement_id),
                CsvField::integer(i64::from(row.position)),
                CsvField::date(row.posted_on),
                CsvField::money(row.amount),
                CsvField::text(row.fitid),
                CsvField::text(row.memo),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(LINES).map_err(corrupt)
}

#[derive(FromRow)]
struct MatchRow {
    id: Uuid,
    item_id: Uuid,
    side: String,
    statement_id: Uuid,
    account_id: Uuid,
    month: NaiveDate,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

async fn matches(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id da conciliação",
        "Id do extrato",
        "Id da conta",
        "Mês",
        "Lado",
        "Id da linha ou do lançamento",
        "Conciliada por",
        "Conciliada em",
    ]);
    each_row(
        conn,
        "SELECT m.id, x.item_id, x.side, m.statement_id, m.account_id, m.month,
                m.created_by, m.created_at
         FROM finance.statement_matches m
         JOIN LATERAL (
           SELECT l.line_id AS item_id, 'line' AS side
           FROM finance.statement_match_lines l WHERE l.match_id = m.id
           UNION ALL
           SELECT t.transaction_id, 'transaction'
           FROM finance.statement_match_transactions t WHERE t.match_id = m.id
         ) x ON true
         WHERE m.company_id = $1 AND (m.id, x.item_id) > ($2, $3)
         ORDER BY m.id, x.item_id
         LIMIT $4",
        company_id,
        (Uuid::nil(), Uuid::nil()),
        |row: &MatchRow| (row.id, row.item_id),
        |row: MatchRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.statement_id),
                CsvField::uuid(row.account_id),
                CsvField::text(format_month(row.month)),
                CsvField::text(match_side(&row.side)?),
                CsvField::uuid(row.item_id),
                CsvField::uuid(row.created_by),
                CsvField::date_time(row.created_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(MATCHES).map_err(corrupt)
}

#[derive(FromRow)]
struct AccountCloseRow {
    id: Uuid,
    account_id: Uuid,
    month: NaiveDate,
    closed_by: Uuid,
    closed_at: DateTime<Utc>,
    system_balance: i64,
    compared_balance: i64,
    compared_source: String,
    statement_id: Option<Uuid>,
    statement_sha256: Option<Vec<u8>>,
    matched_lines: i32,
    reopened_by: Option<Uuid>,
    reopened_at: Option<DateTime<Utc>>,
    reopen_reason: Option<String>,
    reopen_cause: Option<String>,
}

async fn account_closes(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id da conta",
        "Mês",
        "Fechada por",
        "Fechada em",
        "Saldo do sistema",
        "Saldo comparado",
        "Origem do saldo comparado",
        "Id do extrato",
        "SHA-256 do extrato",
        "Linhas conciliadas",
        "Reaberta por",
        "Reaberta em",
        "Motivo da reabertura",
        "Causa da reabertura",
    ]);
    each_row(
        conn,
        "SELECT id, account_id, month, closed_by, closed_at, system_balance, compared_balance,
                compared_source, statement_id, statement_sha256, matched_lines, reopened_by,
                reopened_at, reopen_reason, reopen_cause
         FROM finance.account_period_closes
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &AccountCloseRow| row.id,
        |row: AccountCloseRow| {
            let source = compared_source(&row.compared_source)?;
            let cause = account_reopen_cause(row.reopen_cause.as_deref())?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.account_id),
                CsvField::text(format_month(row.month)),
                CsvField::uuid(row.closed_by),
                CsvField::date_time(row.closed_at),
                CsvField::money(row.system_balance),
                CsvField::money(row.compared_balance),
                CsvField::text(source),
                optional_uuid(row.statement_id),
                optional_hash(row.statement_sha256),
                CsvField::integer(i64::from(row.matched_lines)),
                optional_uuid(row.reopened_by),
                optional_date_time(row.reopened_at),
                optional_text(row.reopen_reason),
                CsvField::text(cause),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(ACCOUNT_CLOSES).map_err(corrupt)
}

#[derive(FromRow)]
struct MonthCloseRow {
    id: Uuid,
    month: NaiveDate,
    closed_by: Uuid,
    closed_at: DateTime<Utc>,
    close_cause: String,
    reopened_by: Option<Uuid>,
    reopened_at: Option<DateTime<Utc>>,
    reopen_reason: Option<String>,
    reopen_cause: Option<String>,
}

async fn month_closes(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Mês",
        "Fechado por",
        "Fechado em",
        "Causa do fechamento",
        "Reaberto por",
        "Reaberto em",
        "Motivo da reabertura",
        "Causa da reabertura",
    ]);
    each_row(
        conn,
        "SELECT id, month, closed_by, closed_at, close_cause, reopened_by, reopened_at,
                reopen_reason, reopen_cause
         FROM finance.month_closes
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &MonthCloseRow| row.id,
        |row: MonthCloseRow| {
            let close_cause = month_close_cause(&row.close_cause)?;
            let reopen_cause = month_reopen_cause(row.reopen_cause.as_deref())?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::text(format_month(row.month)),
                CsvField::uuid(row.closed_by),
                CsvField::date_time(row.closed_at),
                CsvField::text(close_cause),
                optional_uuid(row.reopened_by),
                optional_date_time(row.reopened_at),
                optional_text(row.reopen_reason),
                CsvField::text(reopen_cause),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(MONTH_CLOSES).map_err(corrupt)
}

async fn month_marks(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do fechamento",
        "Mês",
        "Id da nota",
        "Número da nota",
        "Cancelada na SEFAZ em",
    ]);
    each_row(
        conn,
        "SELECT id, month_close_id, month, invoice_id, invoice_number, occurred_at
         FROM finance.month_close_marks
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &MonthMarkRow| row.id,
        |row: MonthMarkRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.month_close_id),
                CsvField::text(format_month(row.month)),
                CsvField::uuid(row.invoice_id),
                CsvField::text(
                    row.invoice_number
                        .map(|n| n.to_string())
                        .unwrap_or_default(),
                ),
                CsvField::date_time(row.occurred_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(MONTH_MARKS).map_err(corrupt)
}

#[derive(FromRow)]
struct MonthMarkRow {
    id: Uuid,
    month_close_id: Uuid,
    month: NaiveDate,
    invoice_id: Uuid,
    invoice_number: Option<i64>,
    occurred_at: DateTime<Utc>,
}

pub async fn export_statements_page(
    pool: &PgPool,
    company_id: Uuid,
    page: u32,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    let Some(index) = page.checked_sub(FIRST_FILE_PAGE) else {
        return Err(corrupt(DomainError::Invalid {
            field: "page",
            message: "A página da exportação é inválida.".to_string(),
        }));
    };
    let index = usize::try_from(index).unwrap_or(usize::MAX);
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let cached = match index {
        0 => None,
        _ => file_snapshots().get(&company_id).cloned(),
    };
    let ids = match cached {
        Some(ids) => ids,
        None => {
            let ids: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM finance.bank_statements WHERE company_id = $1 ORDER BY id",
            )
            .bind(company_id)
            .fetch_all(&mut *tx)
            .await?;
            let ids: Arc<[Uuid]> = ids.into();
            file_snapshots().insert(company_id, ids.clone());
            ids
        }
    };
    let has_more = index.saturating_add(1) < ids.len();
    if !has_more {
        file_snapshots().remove(&company_id);
    }
    let Some(statement_id) = ids.get(index).copied() else {
        tx.commit().await?;
        return Ok((Vec::new(), false));
    };
    let content: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT f.content
         FROM finance.bank_statements s
         JOIN finance.bank_statement_files f ON f.company_id = s.company_id AND f.id = s.file_id
         WHERE s.company_id = $1 AND s.id = $2",
    )
    .bind(company_id)
    .bind(statement_id)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    let entries = match content {
        Some(content) => {
            vec![ExportEntry::new(file_path(statement_id), content).map_err(corrupt)?]
        }
        None => Vec::new(),
    };
    Ok((entries, has_more))
}

#[cfg(test)]
mod tests;
