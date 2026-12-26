use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use shared_kernel::{DomainError, RepositoryError};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{FIRST_LINE, each_row, removal};
use crate::infra::database::corrupt;

const TERMS: &str = "financeiro/fechamento_dos_cartoes.csv";
const BILLS: &str = "financeiro/faturas_dos_cartoes.csv";
const ENTRIES: &str = "financeiro/lancamentos_das_faturas.csv";
const PAYMENTS: &str = "financeiro/pagamentos_das_faturas.csv";
const REFUNDS: &str = "financeiro/reembolsos.csv";
const INTERCOMPANY_REFUNDS: &str = "financeiro/reembolsos_entre_companhias.csv";
const CARRIES: &str = "financeiro/saldos_passados_entre_faturas.csv";

fn entry_kind(kind: &str) -> Result<&'static str, RepositoryError> {
    Ok(match kind {
        "opening" => "Valor já devido",
        "purchase" => "Compra",
        "charge" => "Encargo",
        "credit" => "Crédito",
        "carry" => "Saldo de outra fatura",
        _ => {
            return Err(corrupt(DomainError::Invalid {
                field: "kind",
                message: "O tipo do lançamento da fatura é inválido.".to_string(),
            }));
        }
    })
}

#[derive(FromRow)]
struct TermsRow {
    card_id: Uuid,
    position: i16,
    from_month: NaiveDate,
    closing_day: i16,
    due_day: i16,
}

pub async fn terms(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id do cartão",
        "A partir do mês",
        "Dia do fechamento",
        "Dia do vencimento",
    ]);
    each_row(
        conn,
        "SELECT card_id, position, from_month, closing_day, due_day
         FROM (SELECT t.*, (row_number() OVER (PARTITION BY t.card_id ORDER BY t.from_month))::int2
                 AS position
               FROM finance.credit_card_terms t WHERE t.company_id = $1) t
         WHERE (card_id, position) > ($2, $3)
         ORDER BY card_id, position
         LIMIT $4",
        company_id,
        FIRST_LINE,
        |row: &TermsRow| (row.card_id, row.position),
        |row: TermsRow| {
            csv.row([
                CsvField::uuid(row.card_id),
                CsvField::date(row.from_month),
                CsvField::integer(i64::from(row.closing_day)),
                CsvField::integer(i64::from(row.due_day)),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(TERMS).map_err(corrupt)
}

#[derive(FromRow)]
struct BillRow {
    id: Uuid,
    card_id: Uuid,
    month: NaiveDate,
    closes_on: NaiveDate,
    due_on: NaiveDate,
    total: i64,
    paid: i64,
    taken: i64,
    credit_in: i64,
    open_amount: i64,
    created_at: DateTime<Utc>,
}

pub async fn bills(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do cartão",
        "Mês",
        "Fechamento",
        "Vencimento",
        "Total",
        "Pago",
        "Passado para outra fatura",
        "Crédito da fatura anterior",
        "Em aberto",
        "Criada em",
    ]);
    each_row(
        conn,
        "SELECT b.id, b.card_id, b.month, b.closes_on, b.due_on, f.total, f.paid, f.taken,
                f.credit_in, f.open_amount, b.created_at
         FROM finance.credit_cards c
         CROSS JOIN LATERAL finance.card_bill_figures(c.card_id) f
         JOIN finance.card_bills b ON b.id = f.id
         WHERE c.company_id = $1 AND b.id > $2
         ORDER BY b.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &BillRow| row.id,
        |row: BillRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.card_id),
                CsvField::date(row.month),
                CsvField::date(row.closes_on),
                CsvField::date(row.due_on),
                CsvField::money(row.total),
                CsvField::money(row.paid),
                CsvField::money(row.taken),
                CsvField::money(row.credit_in),
                CsvField::money(row.open_amount),
                CsvField::date_time(row.created_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(BILLS).map_err(corrupt)
}

#[derive(FromRow)]
struct EntryRow {
    entry_id: Uuid,
    number: i16,
    card_id: Uuid,
    kind: String,
    transaction_id: Option<Uuid>,
    bill_id: Uuid,
    amount: i64,
    created_at: DateTime<Utc>,
    reversed_at: Option<DateTime<Utc>>,
}

pub async fn entries(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do cartão",
        "Tipo",
        "Id do lançamento",
        "Número da parcela",
        "Id da fatura",
        "Valor",
        "Criado em",
        "Estornado em",
    ]);
    each_row(
        conn,
        "SELECT i.entry_id, i.number, e.card_id, e.kind, e.transaction_id, i.bill_id, i.amount,
                e.created_at, e.reversed_at
         FROM finance.card_installments i
         JOIN finance.card_entries e ON e.id = i.entry_id AND e.company_id = i.company_id
         WHERE i.company_id = $1 AND (i.entry_id, i.number) > ($2, $3)
         ORDER BY i.entry_id, i.number
         LIMIT $4",
        company_id,
        FIRST_LINE,
        |row: &EntryRow| (row.entry_id, row.number),
        |row: EntryRow| {
            csv.row([
                CsvField::uuid(row.entry_id),
                CsvField::uuid(row.card_id),
                CsvField::text(entry_kind(&row.kind)?),
                row.transaction_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::integer(i64::from(row.number)),
                CsvField::uuid(row.bill_id),
                CsvField::money(row.amount),
                CsvField::date_time(row.created_at),
                removal(row.reversed_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(ENTRIES).map_err(corrupt)
}

#[derive(FromRow)]
struct PaymentRow {
    id: Uuid,
    bill_id: Uuid,
    paid_on: NaiveDate,
    amount: i64,
    bank_transaction_id: Uuid,
    card_transaction_id: Uuid,
    interest_transaction_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    reversed_at: Option<DateTime<Utc>>,
}

pub async fn payments(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id da fatura",
        "Data do pagamento",
        "Valor",
        "Id do lançamento da conta",
        "Id do lançamento do cartão",
        "Id do lançamento dos juros",
        "Criado em",
        "Estornado em",
    ]);
    each_row(
        conn,
        "SELECT id, bill_id, paid_on, amount, bank_transaction_id, card_transaction_id,
                interest_transaction_id, created_at, reversed_at
         FROM finance.card_bill_payments
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &PaymentRow| row.id,
        |row: PaymentRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.bill_id),
                CsvField::date(row.paid_on),
                CsvField::money(row.amount),
                CsvField::uuid(row.bank_transaction_id),
                CsvField::uuid(row.card_transaction_id),
                row.interest_transaction_id
                    .map(CsvField::uuid)
                    .unwrap_or_default(),
                CsvField::date_time(row.created_at),
                removal(row.reversed_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(PAYMENTS).map_err(corrupt)
}

#[derive(FromRow)]
struct CarryRow {
    entry_id: Uuid,
    from_bill_id: Uuid,
    amount: i64,
}

pub async fn carries(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id do lançamento da fatura",
        "Id da fatura de origem",
        "Valor",
    ]);
    each_row(
        conn,
        "SELECT entry_id, from_bill_id, amount FROM finance.card_carries
         WHERE company_id = $1 AND entry_id > $2
         ORDER BY entry_id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &CarryRow| row.entry_id,
        |row: CarryRow| {
            csv.row([
                CsvField::uuid(row.entry_id),
                CsvField::uuid(row.from_bill_id),
                CsvField::money(row.amount),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(CARRIES).map_err(corrupt)
}

#[derive(FromRow)]
struct RefundRow {
    id: Uuid,
    origin: String,
    origin_id: Uuid,
    transaction_id: Option<Uuid>,
    amount: i64,
    refunded_on: NaiveDate,
    created_at: DateTime<Utc>,
    reversed_at: Option<DateTime<Utc>>,
}

fn refund_origin(origin: &str) -> Result<&'static str, RepositoryError> {
    Ok(match origin {
        "settlement" => "Baixa",
        "transaction" => "Lançamento",
        "category" => "Categoria",
        _ => {
            return Err(corrupt(DomainError::Invalid {
                field: "origin",
                message: "A origem do reembolso é inválida.".to_string(),
            }));
        }
    })
}

pub async fn refunds(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Reembolso de",
        "Id da origem",
        "Id do lançamento do cartão",
        "Data",
        "Valor",
        "Criado em",
        "Estornado em",
    ]);
    each_row(
        conn,
        "SELECT r.id, r.origin, r.origin_id, x.id AS transaction_id, r.amount, r.refunded_on,
                r.created_at, r.reversed_at
         FROM finance.expense_refunds r
         LEFT JOIN finance.transactions x
           ON x.origin = 'card_refund' AND x.origin_id = r.id AND x.company_id = r.company_id
         WHERE r.company_id = $1 AND r.id > $2
         ORDER BY r.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &RefundRow| row.id,
        |row: RefundRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::text(refund_origin(&row.origin)?),
                CsvField::uuid(row.origin_id),
                row.transaction_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::date(row.refunded_on),
                CsvField::money(row.amount),
                CsvField::date_time(row.created_at),
                removal(row.reversed_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(REFUNDS).map_err(corrupt)
}

#[derive(FromRow)]
struct IntercompanyRefundRow {
    id: Uuid,
    payment_id: Uuid,
    expense_side: bool,
    other_company_name: String,
    refunded_on: NaiveDate,
    amount: i64,
    reduced_amount: i64,
    expense_refund_id: Option<Uuid>,
    transaction_id: Option<Uuid>,
    offset_id: Option<Uuid>,
    title_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    reversed_at: Option<DateTime<Utc>>,
}

/// The refunds shared with another company (ADR 0053 D10): only this company's own ids, and the
/// other one by its name.
pub async fn intercompany_refunds(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do pagamento",
        "Lado",
        "Outra companhia",
        "Data",
        "Valor",
        "Valor abatido da dívida",
        "Id do reembolso da despesa",
        "Id do lançamento do cartão",
        "Id da compensação",
        "Id da conta gerada",
        "Criado em",
        "Estornado em",
    ]);
    each_row(
        conn,
        "SELECT r.id, r.payment_id, side.expense AS expense_side,
                CASE WHEN side.expense THEN p.account_company_name
                     ELSE p.expense_company_name END AS other_company_name,
                r.refunded_on, r.amount, r.reduced_amount,
                CASE WHEN side.expense THEN r.expense_refund_id END AS expense_refund_id,
                CASE WHEN NOT side.expense THEN r.account_transaction_id END AS transaction_id,
                CASE WHEN side.expense THEN r.expense_reduction_id
                     ELSE r.account_reduction_id END AS offset_id,
                CASE WHEN side.expense THEN r.expense_receivable_id
                     ELSE r.account_payable_id END AS title_id,
                r.created_at, r.reversed_at
         FROM finance.intercompany_refunds r
         JOIN finance.intercompany_payments p ON p.id = r.payment_id
         CROSS JOIN LATERAL (SELECT r.expense_company_id IS NOT DISTINCT FROM $1 AS expense) side
         WHERE (r.expense_company_id = $1 OR r.account_company_id = $1) AND r.id > $2
         ORDER BY r.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &IntercompanyRefundRow| row.id,
        |row: IntercompanyRefundRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.payment_id),
                CsvField::text(if row.expense_side {
                    "Despesa"
                } else {
                    "Cartão"
                }),
                CsvField::text(row.other_company_name),
                CsvField::date(row.refunded_on),
                CsvField::money(row.amount),
                CsvField::money(row.reduced_amount),
                row.expense_refund_id
                    .map(CsvField::uuid)
                    .unwrap_or_default(),
                row.transaction_id.map(CsvField::uuid).unwrap_or_default(),
                row.offset_id.map(CsvField::uuid).unwrap_or_default(),
                row.title_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::date_time(row.created_at),
                removal(row.reversed_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(INTERCOMPANY_REFUNDS).map_err(corrupt)
}
