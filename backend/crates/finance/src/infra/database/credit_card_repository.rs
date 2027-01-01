use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{PageRequest, RepositoryError};
use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use super::document_repository::{bill_has_payroll, is_payroll_payment, restricted_in};
use super::figure_rules::still_owed;
use super::payroll_records::{is_intercompany_payroll_title, payroll_record_titles};
use super::title_repository::{filtered_sql, like_pattern, status_text, titles_by_id};
use super::{conflict, corrupt};
use crate::application::repositories::traits::card_repository::CreditView;
use crate::application::repositories::traits::credit_card_repository::{
    BILL_OPEN_CHANGED, BillCarry, BillDetail, BillLine, BillPaymentView, CREDIT_IN_CHECKED_BILL,
    CardCarry, CardMove, CreditCardLock, CreditCardRepository, CreditChanges, EntryView, NamedBill,
    Payable, PayablePage, PaymentChange, REFUND_OVER_PURCHASE, RefundChange, SettlementBill,
    TermsChange,
};
use crate::application::repositories::traits::title_repository::TitleFilter;
use crate::application::repositories::traits::unit_of_work::Stored;
use crate::enterprise::entities::credit_card::{
    BillDays, BillFigures, BillPayment, CardBill, CardEntry, CardInstallment, CardTerm, CreditCard,
    CreditCardRecord, printed,
};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

#[derive(sqlx::FromRow)]
struct CreditCardRow {
    card_id: Uuid,
    company_id: Uuid,
    account_id: Uuid,
    controlled_from: NaiveDate,
    limit_amount: Option<i64>,
    from_months: Vec<NaiveDate>,
    closing_days: Vec<i16>,
    due_days: Vec<i16>,
    balance: i64,
}

impl CreditCardRow {
    fn into_card(self) -> Result<CreditCard, RepositoryError> {
        let terms = self
            .from_months
            .into_iter()
            .zip(self.closing_days.into_iter().zip(self.due_days))
            .map(|(from_month, (closing, due))| {
                Ok(CardTerm {
                    from_month,
                    days: BillDays::new(closing, due).map_err(corrupt)?,
                })
            })
            .collect::<Result<_, RepositoryError>>()?;
        CreditCard::restore(CreditCardRecord {
            card_id: self.card_id,
            company_id: self.company_id,
            account_id: self.account_id,
            controlled_from: self.controlled_from,
            limit: self.limit_amount,
            terms,
        })
        .map_err(corrupt)
    }
}

macro_rules! select_credit_cards {
    () => {
        "SELECT k.card_id, k.company_id, k.account_id, k.controlled_from, k.limit_amount,
                t.from_months, t.closing_days, t.due_days,
                (a.opening_balance + COALESCE((
                   SELECT SUM(CASE WHEN m.direction = 'in' THEN m.amount ELSE -m.amount END)
                   FROM finance.transactions m
                   WHERE m.account_id = a.id AND m.deleted_at IS NULL), 0))::bigint AS balance
         FROM finance.credit_cards k
         JOIN finance.accounts a ON a.id = k.account_id
         JOIN LATERAL (
           SELECT array_agg(from_month ORDER BY from_month) AS from_months,
                  array_agg(closing_day ORDER BY from_month) AS closing_days,
                  array_agg(due_day ORDER BY from_month) AS due_days
           FROM finance.credit_card_terms WHERE card_id = k.card_id
         ) t ON t.from_months IS NOT NULL
         WHERE k.company_id = $1"
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct FiguresRow {
    id: Uuid,
    card_id: Uuid,
    month: NaiveDate,
    closes_on: NaiveDate,
    due_on: NaiveDate,
    total: i64,
    paid: i64,
    taken: i64,
    credit_in: i64,
    credit_out: i64,
    open_amount: i64,
}

impl FiguresRow {
    pub(super) fn into_figures(self, company_id: Uuid) -> BillFigures {
        BillFigures {
            bill: CardBill {
                id: self.id,
                company_id,
                card_id: self.card_id,
                month: self.month,
                closes_on: self.closes_on,
                due_on: self.due_on,
            },
            total: self.total,
            paid: self.paid,
            taken: self.taken,
            credit_in: self.credit_in,
            credit_out: self.credit_out,
            open_amount: self.open_amount,
        }
    }
}

/// The credit side of these cards: days, balance and the bill of today, when it has a row.
pub(super) async fn credit_views(
    pool: &PgPool,
    company_id: Uuid,
    card_ids: &[Uuid],
) -> Result<HashMap<Uuid, CreditView>, RepositoryError> {
    if card_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<CreditCardRow> =
        sqlx::query_as(concat!(select_credit_cards!(), " AND k.card_id = ANY($2)"))
            .bind(company_id)
            .bind(card_ids)
            .fetch_all(pool)
            .await?;
    let today = today();
    let mut next: HashMap<Uuid, BillFigures> = sqlx::query_as::<_, FiguresRow>(
        "SELECT k.card_id, f.*
         FROM finance.credit_cards k
         CROSS JOIN LATERAL (
           SELECT * FROM finance.card_bill_figures(k.card_id) f
           WHERE f.closes_on > $3 ORDER BY f.month LIMIT 1
         ) f
         WHERE k.company_id = $1 AND k.card_id = ANY($2)",
    )
    .bind(company_id)
    .bind(card_ids)
    .bind(today)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|row| (row.card_id, row.into_figures(company_id)))
    .collect();
    rows.into_iter()
        .map(|row| {
            let balance = row.balance;
            let card = row.into_card()?;
            let current_bill = next
                .remove(&card.card_id())
                .filter(|figures| figures.bill.month == card.month_of(today));
            Ok((
                card.card_id(),
                CreditView {
                    card,
                    balance,
                    current_bill,
                },
            ))
        })
        .collect()
}

async fn figures(
    executor: impl PgExecutor<'_>,
    company_id: Uuid,
    card_id: Uuid,
) -> Result<Vec<BillFigures>, RepositoryError> {
    Ok(sqlx::query_as::<_, FiguresRow>(
        "SELECT k.card_id, f.*
         FROM finance.credit_cards k CROSS JOIN LATERAL finance.card_bill_figures(k.card_id) f
         WHERE k.company_id = $1 AND k.card_id = $2 ORDER BY f.month",
    )
    .bind(company_id)
    .bind(card_id)
    .fetch_all(executor)
    .await?
    .into_iter()
    .map(|row| row.into_figures(company_id))
    .collect())
}

#[derive(sqlx::FromRow)]
struct EntryRow {
    id: Uuid,
    company_id: Uuid,
    card_id: Uuid,
    kind: String,
    transaction_id: Option<Uuid>,
    shift: i16,
    created_at: DateTime<Utc>,
    reversed_at: Option<DateTime<Utc>>,
    numbers: Vec<i16>,
    months: Vec<NaiveDate>,
    amounts: Vec<i64>,
}

impl EntryRow {
    fn into_entry(self) -> Result<CardEntry, RepositoryError> {
        Ok(CardEntry {
            id: self.id,
            company_id: self.company_id,
            card_id: self.card_id,
            kind: self.kind.parse().map_err(corrupt)?,
            transaction_id: self.transaction_id,
            shift: self.shift,
            created_at: self.created_at,
            reversed_at: self.reversed_at,
            installments: self
                .numbers
                .into_iter()
                .zip(self.months.into_iter().zip(self.amounts))
                .map(|(number, (month, amount))| CardInstallment {
                    number,
                    month,
                    amount,
                })
                .collect(),
        })
    }
}

macro_rules! entry_columns {
    () => {
        "e.id, e.company_id, e.card_id, e.kind, e.transaction_id, e.shift, e.created_at,
         e.reversed_at, array_agg(i.number ORDER BY i.number) AS numbers,
         array_agg(b.month ORDER BY i.number) AS months,
         array_agg(i.amount ORDER BY i.number) AS amounts"
    };
}

#[derive(sqlx::FromRow)]
struct EntryViewRow {
    #[sqlx(flatten)]
    entry: EntryRow,
    bill_ids: Vec<Uuid>,
    due_dates: Vec<NaiveDate>,
    occurred_on: Option<NaiveDate>,
    description: Option<String>,
    origin: Option<String>,
    origin_id: Option<Uuid>,
    category_id: Option<Uuid>,
    payroll: bool,
    refunded: i64,
}

impl EntryViewRow {
    fn into_view(self) -> Result<EntryView, RepositoryError> {
        let entry = self.entry.into_entry()?;
        let bills = entry
            .installments
            .iter()
            .zip(self.bill_ids.into_iter().zip(self.due_dates))
            .map(|(part, (bill_id, due_on))| SettlementBill {
                bill_id,
                installment: part.number,
                amount: part.amount,
                due_on,
            })
            .collect();
        Ok(EntryView {
            entry,
            occurred_on: self.occurred_on,
            description: self.description,
            origin: self
                .origin
                .map(|kind| TransactionOrigin::new(&kind, self.origin_id, self.category_id))
                .transpose()
                .map_err(corrupt)?,
            payroll: self.payroll,
            refunded: self.refunded,
            bills,
        })
    }
}

/// Every bill of the company `$1` with its amounts (ADR 0053 D4), as the CTE `bills`, to follow
/// other CTEs. `finance.card_bill_figures` is the same query for one card.
macro_rules! company_bills {
    () => {
        ", bill_lines AS (
           SELECT i.bill_id, SUM(i.amount) AS total
           FROM finance.card_installments i
           JOIN finance.card_entries e ON e.id = i.entry_id AND e.reversed_at IS NULL
           WHERE i.company_id = $1 GROUP BY i.bill_id
         ), bill_paid AS (
           SELECT bill_id, SUM(amount) AS paid FROM finance.card_bill_payments
           WHERE company_id = $1 AND reversed_at IS NULL GROUP BY bill_id
         ), bill_taken AS (
           SELECT r.from_bill_id AS bill_id, SUM(r.amount) AS taken FROM finance.card_carries r
           JOIN finance.card_entries e ON e.id = r.entry_id AND e.reversed_at IS NULL
           WHERE r.company_id = $1 GROUP BY r.from_bill_id
         ), bill_base AS (
           SELECT b.id, b.card_id, b.month, b.closes_on, b.due_on, b.created_at,
                  l.bill_id IS NOT NULL OR p.bill_id IS NOT NULL OR t.bill_id IS NOT NULL
                    AS holds,
                  COALESCE(l.total, 0) AS total, COALESCE(p.paid, 0) AS paid,
                  COALESCE(t.taken, 0) AS taken,
                  SUM(COALESCE(l.total, 0) - COALESCE(p.paid, 0) - COALESCE(t.taken, 0))
                    OVER (PARTITION BY b.card_id ORDER BY b.month) AS running
           FROM finance.card_bills b
           LEFT JOIN bill_lines l ON l.bill_id = b.id
           LEFT JOIN bill_paid p ON p.bill_id = b.id
           LEFT JOIN bill_taken t ON t.bill_id = b.id
           WHERE b.company_id = $1
         ), bill_credit AS (
           SELECT bill_base.*,
                  GREATEST(0, MAX(running) OVER (PARTITION BY card_id ORDER BY month)) - running
                    AS credit_out
           FROM bill_base
         ), bill_received AS (
           SELECT bill_credit.*,
                  COALESCE(LAG(credit_out) OVER (PARTITION BY card_id ORDER BY month), 0)
                    AS credit_in
           FROM bill_credit
         ), bills AS (
           SELECT id, card_id, month, closes_on, due_on, created_at, holds, total::bigint,
                  paid::bigint, taken::bigint, credit_in::bigint, credit_out::bigint,
                  GREATEST(0, total - paid - taken - credit_in)::bigint AS open_amount
           FROM bill_received
         )"
    };
}
pub(super) use company_bills;

/// The filtered titles and the bills as one set, `payable`, over the same parameters as the
/// titles' list; `q` is the parameter of its search.
pub(super) fn payables_sql(filter: &TitleFilter, tail: &str, q: usize) -> String {
    let titles_only = filter.partner_id.is_some()
        || filter.category_id.is_some()
        || filter.origin.is_some()
        || filter.origin_id.is_some()
        || filter.planting_id.is_some()
        || filter.machine_id.is_some()
        || filter.receipt.is_some()
        || filter.invoice.is_some()
        || filter.mismatch
        || filter.payroll == Some(true)
        || filter.not_charged;
    let mut bills = String::new();
    if titles_only {
        bills.push_str(" AND FALSE");
    }
    if filter.q.is_some() {
        bills.push_str(&format!(" AND own.name ILIKE ${q} ESCAPE '\\'"));
    }
    filtered_sql(
        filter,
        &format!(
            "{}, payable AS (
               SELECT f.id AS title_id, NULL::uuid AS bill_id, NULL::text AS card_name, f.id,
                      f.next_due_on, t.created_at, f.owed_amount AS open_amount,
                      f.owed_overdue AS overdue_amount
               FROM filtered f JOIN finance.titles t ON t.id = f.id
               UNION ALL
               SELECT NULL, b.id, own.name, b.id,
                      CASE WHEN b.open_amount > 0 THEN b.due_on END, b.created_at, b.open_amount,
                      CASE WHEN b.due_on < $9 THEN b.open_amount ELSE 0 END
               FROM bills b
               JOIN finance.credit_cards k ON k.card_id = b.card_id
               JOIN finance.accounts own ON own.id = k.account_id
               WHERE b.holds AND ($7::date IS NULL OR b.due_on >= $7)
                 AND ($8::date IS NULL OR b.due_on <= $8)
                 AND ($10::text IS NULL OR ($10 = 'open' AND b.open_amount > 0)
                      OR ($10 = 'overdue' AND b.open_amount > 0 AND b.due_on < $9)
                      OR ($10 = 'settled' AND b.open_amount = 0)){bills}
             ){tail}",
            company_bills!()
        ),
        q,
    )
}

pub(super) const PAYABLES_PAGE: &str = " SELECT p.title_id, p.card_name, b.id, b.card_id, b.month,
            b.closes_on, b.due_on, b.total, b.paid, b.taken, b.credit_in, b.credit_out,
            b.open_amount
     FROM payable p LEFT JOIN bills b ON b.id = p.bill_id
     ORDER BY p.next_due_on ASC NULLS LAST, p.created_at DESC, p.id DESC
     LIMIT $13 OFFSET $14";

const PAYABLES_TOTALS: &str = " SELECT count(*), COALESCE(SUM(open_amount), 0)::bigint,
            COALESCE(SUM(overdue_amount), 0)::bigint
     FROM payable";

/// Whether the transaction `t`, or the expense it refunds, is of a payroll title or category, is
/// what another company paid or was refunded of a payroll title, or pays the debt of such a payment.
/// Takes the settlement `s` of `t` and the joins of `payroll_joins!`.
macro_rules! is_payroll_entry {
    () => {
        concat!(
            "(EXISTS (SELECT 1 FROM finance.payroll_titles p
                  WHERE p.company_id = $1 AND p.title_id IN (s.title_id, fs.title_id))
          OR EXISTS (SELECT 1 FROM finance.titles debt
                     WHERE debt.company_id = $1 AND debt.id IN (s.title_id, fs.title_id)
                       AND ",
            is_intercompany_payroll_title!("debt"),
            ")
          OR EXISTS (SELECT 1 FROM finance.categories c
                     WHERE c.company_id = $1 AND c.is_payroll
                       AND c.id IN (t.category_id, ft.category_id,
                                    CASE f.origin WHEN 'category' THEN f.origin_id END))
          OR (pay.id IS NOT NULL AND ",
            is_payroll_payment!(),
            "))"
        )
    };
}

macro_rules! payroll_joins {
    () => {
        " LEFT JOIN finance.expense_refunds f ON t.origin = 'card_refund' AND f.id = t.origin_id
         LEFT JOIN finance.settlements fs ON f.origin = 'settlement' AND fs.id = f.origin_id
         LEFT JOIN finance.transactions ft ON f.origin = 'transaction' AND ft.id = f.origin_id
         LEFT JOIN finance.intercompany_payments pay
           ON t.origin = 'intercompany' AND pay.id = t.origin_id AND pay.account_company_id = $1 "
    };
}

pub(super) use {is_payroll_entry, payroll_joins};

macro_rules! select_bill_lines {
    () => {
        concat!(
            "SELECT e.id AS entry_id, e.kind,
                COALESCE(title.description, t.description) AS description, t.occurred_on,
                origin.due_on AS carried_from, e.shift,
                i.number AS installment,
                (SELECT count(*) FROM finance.card_installments n WHERE n.entry_id = e.id)
                  AS installments,
                i.amount, s.title_id, s.id AS settlement_id,
                pay.id AS intercompany_payment_id, pay.expense_company_name,
                refund.id AS intercompany_refund_id,
                ",
            is_payroll_entry!(),
            " AS payroll,
                e.reversed_at IS NOT NULL AS reversed, b.due_on
         FROM finance.card_installments i
         JOIN finance.card_entries e ON e.id = i.entry_id
         JOIN finance.card_bills b ON b.id = i.bill_id
         LEFT JOIN finance.transactions t ON t.id = e.transaction_id
         LEFT JOIN finance.settlements s ON t.origin = 'settlement' AND s.id = t.origin_id
         LEFT JOIN finance.titles title ON title.id = s.title_id
",
            payroll_joins!(),
            "LEFT JOIN finance.intercompany_refunds refund
           ON refund.payment_id = pay.id AND refund.account_transaction_id = t.id
          AND refund.account_company_id = $1 AND refund.reversed_at IS NULL
         LEFT JOIN finance.card_carries r ON r.entry_id = e.id
         LEFT JOIN finance.card_bills origin ON origin.id = r.from_bill_id
         WHERE i.company_id = $1"
        )
    };
}

#[derive(sqlx::FromRow)]
struct LineRow {
    entry_id: Uuid,
    kind: String,
    description: Option<String>,
    occurred_on: Option<NaiveDate>,
    carried_from: Option<NaiveDate>,
    shift: i16,
    installment: i16,
    installments: i64,
    amount: i64,
    title_id: Option<Uuid>,
    settlement_id: Option<Uuid>,
    intercompany_payment_id: Option<Uuid>,
    expense_company_name: Option<String>,
    intercompany_refund_id: Option<Uuid>,
    payroll: bool,
    reversed: bool,
    due_on: NaiveDate,
}

impl LineRow {
    fn into_line(self) -> Result<(BillLine, NaiveDate), RepositoryError> {
        Ok((
            BillLine {
                entry_id: self.entry_id,
                kind: self.kind.parse().map_err(corrupt)?,
                description: self.description,
                carried_from: self.carried_from,
                shift: self.shift,
                occurred_on: self.occurred_on,
                installment: self.installment,
                installments: self.installments,
                amount: self.amount,
                title_id: self.title_id,
                settlement_id: self.settlement_id,
                intercompany: self.intercompany_payment_id.zip(self.expense_company_name),
                intercompany_refund_id: self.intercompany_refund_id,
                payroll: self.payroll,
                reversed: self.reversed,
            },
            self.due_on,
        ))
    }
}

#[derive(sqlx::FromRow)]
struct PaymentRow {
    id: Uuid,
    amount: i64,
    interest: i64,
    paid_on: NaiveDate,
    account_id: Uuid,
    account_name: String,
    reversed: bool,
    missing_receipt: bool,
}

impl From<PaymentRow> for BillPaymentView {
    fn from(row: PaymentRow) -> Self {
        Self {
            id: row.id,
            amount: row.amount,
            interest: row.interest,
            paid_on: row.paid_on,
            account_id: row.account_id,
            account_name: row.account_name,
            reversed: row.reversed,
            missing_receipt: row.missing_receipt,
            documents_restricted: false,
        }
    }
}

#[derive(sqlx::FromRow)]
struct PayableRow {
    title_id: Option<Uuid>,
    card_name: Option<String>,
    #[sqlx(flatten)]
    bill: OptionalFigures,
}

#[derive(sqlx::FromRow)]
struct OptionalFigures {
    id: Option<Uuid>,
    card_id: Option<Uuid>,
    month: Option<NaiveDate>,
    closes_on: Option<NaiveDate>,
    due_on: Option<NaiveDate>,
    total: Option<i64>,
    paid: Option<i64>,
    taken: Option<i64>,
    credit_in: Option<i64>,
    credit_out: Option<i64>,
    open_amount: Option<i64>,
}

impl OptionalFigures {
    fn into_row(self) -> Option<FiguresRow> {
        Some(FiguresRow {
            id: self.id?,
            card_id: self.card_id?,
            month: self.month?,
            closes_on: self.closes_on?,
            due_on: self.due_on?,
            total: self.total?,
            paid: self.paid?,
            taken: self.taken?,
            credit_in: self.credit_in?,
            credit_out: self.credit_out?,
            open_amount: self.open_amount?,
        })
    }
}

async fn snapshot(
    pool: &PgPool,
) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

#[derive(sqlx::FromRow)]
struct StoredPaymentRow {
    id: Uuid,
    company_id: Uuid,
    card_id: Uuid,
    bill_id: Uuid,
    amount: i64,
    paid_on: NaiveDate,
    bank_transaction_id: Uuid,
    card_transaction_id: Uuid,
    interest_transaction_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    reversed_at: Option<DateTime<Utc>>,
}

impl From<StoredPaymentRow> for BillPayment {
    fn from(row: StoredPaymentRow) -> Self {
        Self {
            id: row.id,
            company_id: row.company_id,
            card_id: row.card_id,
            bill_id: row.bill_id,
            amount: row.amount,
            paid_on: row.paid_on,
            bank_transaction_id: row.bank_transaction_id,
            card_transaction_id: row.card_transaction_id,
            interest_transaction_id: row.interest_transaction_id,
            created_at: row.created_at,
            reversed_at: row.reversed_at,
        }
    }
}

async fn checked_months(
    executor: impl PgExecutor<'_>,
    company_id: Uuid,
    account_id: Uuid,
) -> Result<Vec<NaiveDate>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT month FROM finance.account_period_closes
         WHERE company_id = $1 AND account_id = $2 AND compared_source = 'bill'
           AND reopened_at IS NULL",
    )
    .bind(company_id)
    .bind(account_id)
    .fetch_all(executor)
    .await?)
}

/// What the printed bill of the month must show (ADR 0053 D7); `None` when the account has no
/// bills.
pub(super) async fn bill_figure(
    conn: &mut PgConnection,
    company_id: Uuid,
    account_id: Uuid,
    month: NaiveDate,
) -> Result<Option<i64>, RepositoryError> {
    let card_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT card_id FROM finance.credit_cards WHERE company_id = $1 AND account_id = $2",
    )
    .bind(company_id)
    .bind(account_id)
    .fetch_optional(&mut *conn)
    .await?;
    match card_id {
        Some(card_id) => Ok(Some(printed(
            &figures(conn, company_id, card_id).await?,
            month,
        ))),
        None => Ok(None),
    }
}

/// Step 4 of the lock order for the closing: the card of the account, with the month's bill
/// written when nothing entered it, and only then its figure.
pub(super) async fn hold_bill_to_close(
    conn: &mut PgConnection,
    company_id: Uuid,
    account_id: Uuid,
    month: NaiveDate,
) -> Result<Option<i64>, RepositoryError> {
    let held = sqlx::query(
        "SELECT 1 FROM finance.credit_cards WHERE company_id = $1 AND account_id = $2 FOR UPDATE",
    )
    .bind(company_id)
    .bind(account_id)
    .execute(&mut *conn)
    .await?;
    if held.rows_affected() == 0 {
        return Ok(None);
    }
    let card = sqlx::query_as::<_, CreditCardRow>(concat!(
        select_credit_cards!(),
        " AND k.account_id = $2"
    ))
    .bind(company_id)
    .bind(account_id)
    .fetch_one(&mut *conn)
    .await?
    .into_card()?;
    insert_bill(conn, &card.bill(month)).await?;
    bill_figure(conn, company_id, account_id, month).await
}

pub struct PgCreditCardRepository {
    pool: PgPool,
}

impl PgCreditCardRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CreditCardRepository for PgCreditCardRepository {
    async fn of_accounts(
        &self,
        company_id: Uuid,
        account_ids: &[Uuid],
    ) -> Result<Vec<CreditCard>, RepositoryError> {
        sqlx::query_as::<_, CreditCardRow>(concat!(
            select_credit_cards!(),
            " AND k.account_id = ANY($2) ORDER BY k.card_id"
        ))
        .bind(company_id)
        .bind(account_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(CreditCardRow::into_card)
        .collect()
    }

    async fn bills_closed_through(
        &self,
        company_id: Uuid,
        account_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, NaiveDate>, RepositoryError> {
        let rows: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT account_id, max(month) FROM finance.account_period_closes
             WHERE company_id = $1 AND account_id = ANY($2) AND compared_source = 'bill'
               AND reopened_at IS NULL
             GROUP BY account_id",
        )
        .bind(company_id)
        .bind(account_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn checked_months(
        &self,
        company_id: Uuid,
        account_id: Uuid,
    ) -> Result<Vec<NaiveDate>, RepositoryError> {
        checked_months(&self.pool, company_id, account_id).await
    }

    async fn payment(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<BillPayment>, RepositoryError> {
        Ok(sqlx::query_as::<_, StoredPaymentRow>(
            "SELECT p.id, p.company_id, b.card_id, p.bill_id, p.amount, p.paid_on,
                    p.bank_transaction_id, p.card_transaction_id, p.interest_transaction_id,
                    p.created_at, p.reversed_at
             FROM finance.card_bill_payments p JOIN finance.card_bills b ON b.id = p.bill_id
             WHERE p.company_id = $1 AND p.id = $2 AND p.reversed_at IS NULL",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(BillPayment::from))
    }

    async fn is_interest(
        &self,
        company_id: Uuid,
        transaction_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.card_bill_payments
               WHERE interest_transaction_id = $2 AND company_id = $1 AND reversed_at IS NULL)",
        )
        .bind(company_id)
        .bind(transaction_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn figures(
        &self,
        company_id: Uuid,
        card_id: Uuid,
    ) -> Result<Vec<BillFigures>, RepositoryError> {
        figures(&self.pool, company_id, card_id).await
    }

    async fn entry(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<EntryView>, RepositoryError> {
        sqlx::query_as::<_, EntryViewRow>(concat!(
            "SELECT ",
            entry_columns!(),
            ", array_agg(b.id ORDER BY i.number) AS bill_ids,
               array_agg(b.due_on ORDER BY i.number) AS due_dates,
               t.occurred_on, COALESCE(title.description, t.description) AS description,
               t.origin, t.origin_id, t.category_id,
               ",
            is_payroll_entry!(),
            " AS payroll,
               COALESCE((
                 SELECT SUM(r.amount) FROM finance.expense_refunds r
                 WHERE r.company_id = $1 AND r.reversed_at IS NULL
                   AND r.origin = CASE t.origin WHEN 'settlement' THEN 'settlement'
                                                ELSE 'transaction' END
                   AND r.origin_id = CASE t.origin WHEN 'settlement' THEN t.origin_id
                                                   ELSE t.id END), 0)::bigint AS refunded
             FROM finance.card_entries e
             JOIN finance.card_installments i ON i.entry_id = e.id
             JOIN finance.card_bills b ON b.id = i.bill_id
             LEFT JOIN finance.transactions t ON t.id = e.transaction_id
             LEFT JOIN finance.settlements s
               ON t.origin = 'settlement' AND s.id = t.origin_id AND s.company_id = $1
             LEFT JOIN finance.titles title ON title.id = s.title_id AND title.company_id = $1",
            payroll_joins!(),
            "WHERE e.company_id = $1 AND e.id = $2 AND e.reversed_at IS NULL
             GROUP BY e.id, t.id, s.id, title.id, f.id, fs.id, ft.id, pay.id"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(EntryViewRow::into_view)
        .transpose()
    }

    async fn entry_of(
        &self,
        company_id: Uuid,
        transaction_id: Uuid,
    ) -> Result<Option<CardEntry>, RepositoryError> {
        sqlx::query_as::<_, EntryRow>(concat!(
            "SELECT ",
            entry_columns!(),
            " FROM finance.card_entries e
             JOIN finance.card_installments i ON i.entry_id = e.id
             JOIN finance.card_bills b ON b.id = i.bill_id
             WHERE e.company_id = $1 AND e.transaction_id = $2 AND e.reversed_at IS NULL
             GROUP BY e.id"
        ))
        .bind(company_id)
        .bind(transaction_id)
        .fetch_optional(&self.pool)
        .await?
        .map(EntryRow::into_entry)
        .transpose()
    }

    async fn bills_of_settlements(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<SettlementBill>>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, i16, i64, NaiveDate)> = sqlx::query_as(
            "SELECT t.origin_id, b.id, i.number, i.amount, b.due_on
             FROM finance.transactions t
             JOIN finance.card_entries e ON e.transaction_id = t.id
             JOIN finance.card_installments i ON i.entry_id = e.id
             JOIN finance.card_bills b ON b.id = i.bill_id
             WHERE t.company_id = $1 AND t.origin = 'settlement' AND t.origin_id = ANY($2)
             ORDER BY t.origin_id, i.number",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        let mut bills: HashMap<Uuid, Vec<SettlementBill>> = HashMap::new();
        for (settlement_id, bill_id, installment, amount, due_on) in rows {
            bills
                .entry(settlement_id)
                .or_default()
                .push(SettlementBill {
                    bill_id,
                    installment,
                    amount,
                    due_on,
                });
        }
        Ok(bills)
    }

    async fn bill(
        &self,
        company_id: Uuid,
        id: Uuid,
        hidden_partners: &[Uuid],
    ) -> Result<Option<BillDetail>, RepositoryError> {
        let mut tx = snapshot(&self.pool).await?;
        let Some((card_id, card_name)): Option<(Uuid, String)> = sqlx::query_as(
            "SELECT b.card_id, own.name FROM finance.card_bills b
             JOIN finance.credit_cards k ON k.card_id = b.card_id
             JOIN finance.accounts own ON own.id = k.account_id
             WHERE b.company_id = $1 AND b.id = $2",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Ok(None);
        };
        let Some(bill) = figures(&mut *tx, company_id, card_id)
            .await?
            .into_iter()
            .find(|figures| figures.bill.id == id)
        else {
            return Ok(None);
        };
        let lines = sqlx::query_as::<_, LineRow>(concat!(
            select_bill_lines!(),
            " AND i.bill_id = $2
              ORDER BY t.occurred_on NULLS FIRST, e.created_at, e.id, i.number"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|row| row.into_line().map(|(line, _)| line))
        .collect::<Result<_, _>>()?;
        let mut payments = sqlx::query_as::<_, PaymentRow>(
            "SELECT p.id, p.amount, COALESCE(j.amount, 0) AS interest, p.paid_on,
                    a.id AS account_id, a.name AS account_name,
                    p.reversed_at IS NOT NULL AS reversed,
                    p.reversed_at IS NULL AND NOT EXISTS (
                      SELECT 1 FROM finance.document_links l
                      JOIN finance.documents d ON d.id = l.document_id AND d.purged_at IS NULL
                      WHERE l.card_bill_payment_id = p.id AND l.unlinked_at IS NULL
                        AND l.doc_type IN ('comprovante', 'recibo')) AS missing_receipt
             FROM finance.card_bill_payments p
             JOIN finance.transactions t ON t.id = p.bank_transaction_id
             JOIN finance.accounts a ON a.id = t.account_id
             LEFT JOIN finance.transactions j ON j.id = p.interest_transaction_id
             WHERE p.company_id = $1 AND p.bill_id = $2
             ORDER BY p.paid_on, p.created_at, p.id",
        )
        .bind(company_id)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(BillPaymentView::from)
        .collect::<Vec<_>>();
        let carries = sqlx::query_as::<_, (Uuid, i64, i64, NaiveDate, bool)>(
            "SELECT r.entry_id, r.amount, count(*), min(b.due_on), e.reversed_at IS NOT NULL
             FROM finance.card_carries r
             JOIN finance.card_entries e ON e.id = r.entry_id
             JOIN finance.card_installments i ON i.entry_id = e.id
             JOIN finance.card_bills b ON b.id = i.bill_id
             WHERE r.company_id = $1 AND r.from_bill_id = $2
             GROUP BY r.entry_id, e.id ORDER BY e.created_at, e.id",
        )
        .bind(company_id)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(
            |(entry_id, amount, parts, first_due_on, reversed)| BillCarry {
                entry_id,
                amount,
                parts,
                first_due_on,
                reversed,
            },
        )
        .collect();
        let payroll: bool = sqlx::query_scalar(concat!(
            "WITH ",
            payroll_record_titles!(),
            " SELECT ",
            bill_has_payroll!("$2")
        ))
        .bind(company_id)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        let linked: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT p.id, l.document_id FROM finance.card_bill_payments p
             JOIN finance.document_links l
               ON l.card_bill_payment_id = p.id AND l.unlinked_at IS NULL
             JOIN finance.documents d ON d.id = l.document_id AND d.purged_at IS NULL
             WHERE p.company_id = $1 AND p.bill_id = $2",
        )
        .bind(company_id)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        let documents: Vec<Uuid> = linked.iter().map(|(_, document)| *document).collect();
        let restricted = restricted_in(&mut tx, company_id, &documents, hidden_partners).await?;
        for payment in &mut payments {
            payment.documents_restricted = payroll
                || linked
                    .iter()
                    .any(|(id, document)| *id == payment.id && restricted.contains(document));
        }
        Ok(Some(BillDetail {
            payroll,
            bill: NamedBill {
                figures: bill,
                card_name,
            },
            lines,
            payments,
            carries,
        }))
    }

    async fn entries_outside(
        &self,
        company_id: Uuid,
        card_id: Uuid,
        month: NaiveDate,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<(BillLine, NaiveDate)>, RepositoryError> {
        sqlx::query_as::<_, LineRow>(concat!(
            select_bill_lines!(),
            " AND e.card_id = $2 AND i.number = 1 AND e.reversed_at IS NULL AND b.month <> $3
              AND t.occurred_on BETWEEN $4 AND $5
              ORDER BY t.occurred_on, e.created_at, e.id"
        ))
        .bind(company_id)
        .bind(card_id)
        .bind(month)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(LineRow::into_line)
        .collect()
    }

    async fn payables(
        &self,
        company_id: Uuid,
        filter: &TitleFilter,
        today: NaiveDate,
        page: &PageRequest,
    ) -> Result<PayablePage, RepositoryError> {
        let origin = filter.origin.map(|origin| origin.as_str());
        let status = filter.status.map(status_text);
        let search = like_pattern(filter.q.as_deref());
        let mut tx = snapshot(&self.pool).await?;
        let rows = sqlx::query_as::<_, PayableRow>(sqlx::AssertSqlSafe(still_owed(&payables_sql(
            filter,
            PAYABLES_PAGE,
            15,
        ))))
        .bind(company_id)
        .bind(TitleKind::Payable.as_str())
        .bind(filter.partner_id)
        .bind(filter.category_id)
        .bind(origin)
        .bind(filter.origin_id)
        .bind(filter.due.from())
        .bind(filter.due.to())
        .bind(today)
        .bind(status)
        .bind(filter.planting_id)
        .bind(filter.machine_id)
        .bind(page.limit())
        .bind(page.offset());
        let rows = match &search {
            Some(pattern) => rows.bind(pattern),
            None => rows,
        }
        .fetch_all(&mut *tx)
        .await?;
        let totals = sqlx::query_as::<_, (i64, i64, i64)>(sqlx::AssertSqlSafe(still_owed(
            &payables_sql(filter, PAYABLES_TOTALS, 13),
        )))
        .bind(company_id)
        .bind(TitleKind::Payable.as_str())
        .bind(filter.partner_id)
        .bind(filter.category_id)
        .bind(origin)
        .bind(filter.origin_id)
        .bind(filter.due.from())
        .bind(filter.due.to())
        .bind(today)
        .bind(status)
        .bind(filter.planting_id)
        .bind(filter.machine_id);
        let (total, open_amount, overdue_amount) = match &search {
            Some(pattern) => totals.bind(pattern),
            None => totals,
        }
        .fetch_one(&mut *tx)
        .await?;
        let ids: Vec<Uuid> = rows.iter().filter_map(|row| row.title_id).collect();
        let mut titles = titles_by_id(&mut tx, company_id, &ids).await?;
        let items = rows
            .into_iter()
            .filter_map(|row| match row.title_id {
                Some(id) => titles
                    .remove(&id)
                    .map(|title| Payable::Title(Box::new(title))),
                None => row
                    .bill
                    .into_row()
                    .zip(row.card_name)
                    .map(|(row, card_name)| {
                        Payable::Bill(Box::new(NamedBill {
                            figures: row.into_figures(company_id),
                            card_name,
                        }))
                    }),
            })
            .collect();
        Ok(PayablePage {
            items,
            total,
            open_amount,
            overdue_amount,
        })
    }
}

/// Step 4 of D4's lock order. The card's version is read by a statement of its own, after the
/// lock: whoever changed the card held the same row.
pub(super) async fn lock_credit_cards(
    conn: &mut PgConnection,
    locks: &[CreditCardLock],
) -> Result<(), RepositoryError> {
    let mut locks: Vec<&CreditCardLock> = locks.iter().collect();
    locks.sort_by_key(|lock| lock.card_id);
    for lock in locks {
        sqlx::query(
            "SELECT 1 FROM finance.credit_cards WHERE card_id = $1 AND company_id = $2 FOR UPDATE",
        )
        .bind(lock.card_id)
        .bind(lock.company_id)
        .execute(&mut *conn)
        .await?;
        let version: Option<i64> = sqlx::query_scalar(
            "SELECT version FROM finance.cards
             WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL",
        )
        .bind(lock.card_id)
        .bind(lock.company_id)
        .fetch_optional(&mut *conn)
        .await?;
        if version != Some(lock.version) {
            return Err(conflict("cards"));
        }
        if lock.nothing_owed
            && figures(&mut *conn, lock.company_id, lock.card_id)
                .await?
                .iter()
                .any(|bill| bill.open_amount > 0)
        {
            return Err(conflict("card_bills"));
        }
    }
    Ok(())
}

async fn write_term(
    conn: &mut PgConnection,
    card_id: Uuid,
    company_id: Uuid,
    term: &CardTerm,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.credit_card_terms
           (card_id, company_id, from_month, closing_day, due_day)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (card_id, from_month)
         DO UPDATE SET closing_day = EXCLUDED.closing_day, due_day = EXCLUDED.due_day",
    )
    .bind(card_id)
    .bind(company_id)
    .bind(term.from_month)
    .bind(term.days.closing())
    .bind(term.days.due())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn change_terms(
    conn: &mut PgConnection,
    change: &TermsChange,
) -> Result<(), RepositoryError> {
    if today() >= change.current_closes_on {
        return Err(conflict("card_bills"));
    }
    write_term(conn, change.card_id, change.company_id, &change.term).await?;
    let stored: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM finance.card_bills
         WHERE card_id = $1 AND company_id = $2 AND month >= $3 ORDER BY month",
    )
    .bind(change.card_id)
    .bind(change.company_id)
    .bind(change.term.from_month)
    .fetch_all(&mut *conn)
    .await?;
    let ids: Vec<Uuid> = change.bills.iter().map(|bill| bill.id).collect();
    if stored != ids {
        return Err(conflict("card_bills"));
    }
    sqlx::query(
        "UPDATE finance.card_bills b SET closes_on = n.closes_on, due_on = n.due_on
         FROM UNNEST($2::uuid[], $3::date[], $4::date[]) AS n (id, closes_on, due_on)
         WHERE b.id = n.id AND b.company_id = $1",
    )
    .bind(change.company_id)
    .bind(&ids)
    .bind(
        change
            .bills
            .iter()
            .map(|bill| bill.closes_on)
            .collect::<Vec<_>>(),
    )
    .bind(
        change
            .bills
            .iter()
            .map(|bill| bill.due_on)
            .collect::<Vec<_>>(),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The cards' own rows, after their accounts.
pub(super) async fn write_credit_cards(
    conn: &mut PgConnection,
    changes: &CreditChanges,
) -> Result<(), RepositoryError> {
    for card in &changes.cards {
        sqlx::query(
            "INSERT INTO finance.credit_cards
               (card_id, company_id, account_id, controlled_from, limit_amount)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(card.card_id())
        .bind(card.company_id())
        .bind(card.account_id())
        .bind(card.controlled_from())
        .bind(card.limit())
        .execute(&mut *conn)
        .await?;
        for term in card.terms() {
            write_term(conn, card.card_id(), card.company_id(), term).await?;
        }
    }
    for card in &changes.limits {
        sqlx::query(
            "UPDATE finance.credit_cards SET limit_amount = $3
             WHERE card_id = $1 AND company_id = $2",
        )
        .bind(card.card_id())
        .bind(card.company_id())
        .bind(card.limit())
        .execute(&mut *conn)
        .await?;
    }
    for change in &changes.terms {
        change_terms(conn, change).await?;
    }
    Ok(())
}

async fn insert_bill(conn: &mut PgConnection, bill: &CardBill) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.card_bills
           (id, company_id, card_id, month, closes_on, due_on, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, now())
         ON CONFLICT (card_id, month) DO NOTHING",
    )
    .bind(bill.id)
    .bind(bill.company_id)
    .bind(bill.card_id)
    .bind(bill.month)
    .bind(bill.closes_on)
    .bind(bill.due_on)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_entry(conn: &mut PgConnection, entry: &CardEntry) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.card_entries
           (id, company_id, card_id, kind, transaction_id, created_at)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(entry.id)
    .bind(entry.company_id)
    .bind(entry.card_id)
    .bind(entry.kind.as_str())
    .bind(entry.transaction_id)
    .bind(entry.created_at)
    .execute(&mut *conn)
    .await?;
    let parts = &entry.installments;
    let written = sqlx::query(
        "INSERT INTO finance.card_installments (entry_id, number, company_id, bill_id, amount)
         SELECT $1, n.number, $2, b.id, n.amount
         FROM UNNEST($4::smallint[], $5::date[], $6::bigint[]) AS n (number, month, amount)
         JOIN finance.card_bills b
           ON b.card_id = $3 AND b.company_id = $2 AND b.month = n.month
         ORDER BY n.number",
    )
    .bind(entry.id)
    .bind(entry.company_id)
    .bind(entry.card_id)
    .bind(parts.iter().map(|part| part.number).collect::<Vec<_>>())
    .bind(parts.iter().map(|part| part.month).collect::<Vec<_>>())
    .bind(parts.iter().map(|part| part.amount).collect::<Vec<_>>())
    .execute(&mut *conn)
    .await?;
    if usize::try_from(written.rows_affected()).ok() != Some(parts.len()) {
        return Err(conflict("card_bills"));
    }
    Ok(())
}

/// Read again under the card's lock: the bills the use case took the keys of, none with a live
/// payment.
async fn check_unpaid(conn: &mut PgConnection, entry: &CardEntry) -> Result<(), RepositoryError> {
    let stored: Vec<(NaiveDate, bool)> = sqlx::query_as(
        "SELECT b.month, EXISTS (
                  SELECT 1 FROM finance.card_bill_payments p
                  WHERE p.bill_id = b.id AND p.reversed_at IS NULL)
         FROM finance.card_installments i JOIN finance.card_bills b ON b.id = i.bill_id
         WHERE i.entry_id = $1 AND i.company_id = $2 ORDER BY i.number",
    )
    .bind(entry.id)
    .bind(entry.company_id)
    .fetch_all(&mut *conn)
    .await?;
    let read = entry.installments.iter().map(|part| (part.month, false));
    if read.eq(stored) {
        Ok(())
    } else {
        Err(conflict("card_bills"))
    }
}

/// A purchase or a charge with a live refund stays.
pub(super) const IS_REFUNDED: &str = "SELECT EXISTS (
       SELECT 1 FROM finance.transactions t
       JOIN finance.expense_refunds r
         ON r.company_id = t.company_id AND r.reversed_at IS NULL
        AND r.origin = CASE t.origin WHEN 'settlement' THEN 'settlement' ELSE 'transaction' END
        AND r.origin_id = CASE t.origin WHEN 'settlement' THEN t.origin_id ELSE t.id END
       WHERE t.id = $1 AND t.company_id = $2)";

async fn check_not_refunded(
    conn: &mut PgConnection,
    entry: &CardEntry,
) -> Result<(), RepositoryError> {
    let refunded: bool = sqlx::query_scalar(IS_REFUNDED)
        .bind(entry.transaction_id)
        .bind(entry.company_id)
        .fetch_one(&mut *conn)
        .await?;
    if refunded {
        return Err(conflict("expense_refunds"));
    }
    Ok(())
}

async fn write_move(conn: &mut PgConnection, change: &CardMove) -> Result<(), RepositoryError> {
    let (before, after) = (&change.before, &change.after);
    check_unpaid(conn, before).await?;
    let parts = &after.installments;
    let moved = sqlx::query(
        "UPDATE finance.card_installments i SET bill_id = b.id
         FROM UNNEST($4::smallint[], $5::date[]) AS n (number, month)
         JOIN finance.card_bills b
           ON b.card_id = $3 AND b.company_id = $2 AND b.month = n.month
         WHERE i.entry_id = $1 AND i.company_id = $2 AND i.number = n.number",
    )
    .bind(after.id)
    .bind(after.company_id)
    .bind(after.card_id)
    .bind(parts.iter().map(|part| part.number).collect::<Vec<_>>())
    .bind(parts.iter().map(|part| part.month).collect::<Vec<_>>())
    .execute(&mut *conn)
    .await?;
    let shifted = sqlx::query(
        "UPDATE finance.card_entries SET shift = $3
         WHERE id = $1 AND company_id = $2 AND shift = $4 AND reversed_at IS NULL",
    )
    .bind(after.id)
    .bind(after.company_id)
    .bind(after.shift)
    .bind(before.shift)
    .execute(&mut *conn)
    .await?;
    if usize::try_from(moved.rows_affected()).ok() != Some(parts.len())
        || shifted.rows_affected() != 1
    {
        return Err(conflict("card_entries"));
    }
    Ok(())
}

async fn write_carry(conn: &mut PgConnection, carry: &CardCarry) -> Result<(), RepositoryError> {
    let entry = &carry.entry;
    if !figures(&mut *conn, entry.company_id, entry.card_id)
        .await?
        .iter()
        .any(|bill| bill.bill.id == carry.from_bill_id && bill.open_amount == carry.amount)
    {
        return Err(RepositoryError::Conflict(BILL_OPEN_CHANGED.to_string()));
    }
    insert_entry(conn, entry).await?;
    sqlx::query(
        "INSERT INTO finance.card_carries (entry_id, company_id, from_bill_id, amount)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(entry.id)
    .bind(entry.company_id)
    .bind(carry.from_bill_id)
    .bind(carry.amount)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn write_refund(
    conn: &mut PgConnection,
    change: &RefundChange,
) -> Result<(), RepositoryError> {
    match change {
        RefundChange::New { refund, entry_id } => {
            if let Some(entry_id) = entry_id {
                let left: i64 = sqlx::query_scalar(
                    "SELECT (COALESCE((
                               SELECT SUM(i.amount) FROM finance.card_installments i
                               JOIN finance.card_entries e
                                 ON e.id = i.entry_id AND e.reversed_at IS NULL
                               WHERE e.id = $1 AND e.company_id = $2), 0)
                             - COALESCE((
                               SELECT SUM(r.amount) FROM finance.expense_refunds r
                               WHERE r.company_id = $2 AND r.origin = $3 AND r.origin_id = $4
                                 AND r.reversed_at IS NULL), 0))::bigint",
                )
                .bind(entry_id)
                .bind(refund.company_id)
                .bind(refund.origin.as_str())
                .bind(refund.origin.id())
                .fetch_one(&mut *conn)
                .await?;
                if refund.amount > left {
                    return Err(RepositoryError::Conflict(REFUND_OVER_PURCHASE.to_string()));
                }
            }
            sqlx::query(
                "INSERT INTO finance.expense_refunds
                   (id, company_id, origin, origin_id, amount, refunded_on, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(refund.id)
            .bind(refund.company_id)
            .bind(refund.origin.as_str())
            .bind(refund.origin.id())
            .bind(refund.amount)
            .bind(refund.refunded_on)
            .bind(refund.created_at)
            .execute(&mut *conn)
            .await?;
        }
        RefundChange::Reversed {
            id,
            company_id,
            reversed_at,
        } => {
            let reversed = sqlx::query(
                "UPDATE finance.expense_refunds SET reversed_at = $3
                 WHERE id = $1 AND company_id = $2 AND reversed_at IS NULL",
            )
            .bind(id)
            .bind(company_id)
            .bind(reversed_at)
            .execute(&mut *conn)
            .await?;
            if reversed.rows_affected() != 1 {
                return Err(conflict("expense_refunds"));
            }
        }
    }
    Ok(())
}

async fn write_payment(
    conn: &mut PgConnection,
    change: &PaymentChange,
) -> Result<(), RepositoryError> {
    let payment = change.payment();
    let bills = figures(&mut *conn, payment.company_id, payment.card_id).await?;
    match change {
        PaymentChange::Paid {
            expected_open_amount,
            ..
        } => {
            if !bills.iter().any(|bill| {
                bill.bill.id == payment.bill_id && bill.open_amount == *expected_open_amount
            }) {
                return Err(RepositoryError::Conflict(BILL_OPEN_CHANGED.to_string()));
            }
            sqlx::query(
                "INSERT INTO finance.card_bill_payments
                   (id, company_id, bill_id, amount, paid_on, bank_transaction_id,
                    card_transaction_id, interest_transaction_id, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(payment.id)
            .bind(payment.company_id)
            .bind(payment.bill_id)
            .bind(payment.amount)
            .bind(payment.paid_on)
            .bind(payment.bank_transaction_id)
            .bind(payment.card_transaction_id)
            .bind(payment.interest_transaction_id)
            .bind(payment.created_at)
            .execute(&mut *conn)
            .await?;
        }
        PaymentChange::Undone(_) => {
            let account_id: Uuid = sqlx::query_scalar(
                "SELECT account_id FROM finance.credit_cards WHERE card_id = $1",
            )
            .bind(payment.card_id)
            .fetch_one(&mut *conn)
            .await?;
            let checked = checked_months(&mut *conn, payment.company_id, account_id).await?;
            if payment.credit_undone_in(&bills, &checked).is_some() {
                return Err(RepositoryError::Conflict(
                    CREDIT_IN_CHECKED_BILL.to_string(),
                ));
            }
            let undone = sqlx::query(
                "UPDATE finance.card_bill_payments SET reversed_at = $3
                 WHERE id = $1 AND company_id = $2 AND reversed_at IS NULL",
            )
            .bind(payment.id)
            .bind(payment.company_id)
            .bind(payment.reversed_at)
            .execute(&mut *conn)
            .await?;
            if undone.rows_affected() != 1 {
                return Err(conflict("card_bill_payments"));
            }
        }
    }
    Ok(())
}

/// The bills, the entries and the payments, after the transactions they point to.
pub(super) async fn write_card_entries(
    conn: &mut PgConnection,
    changes: &CreditChanges,
) -> Result<(), RepositoryError> {
    for bill in &changes.bills {
        insert_bill(conn, bill).await?;
    }
    for change in &changes.entries {
        match change {
            Stored::New(entry) => insert_entry(conn, entry).await?,
            Stored::Changed(entry) => {
                check_unpaid(conn, entry).await?;
                check_not_refunded(conn, entry).await?;
                let reversed = sqlx::query(
                    "UPDATE finance.card_entries SET reversed_at = $3
                     WHERE id = $1 AND company_id = $2 AND reversed_at IS NULL",
                )
                .bind(entry.id)
                .bind(entry.company_id)
                .bind(entry.reversed_at)
                .execute(&mut *conn)
                .await?;
                if reversed.rows_affected() != 1 {
                    return Err(conflict("card_entries"));
                }
            }
        }
    }
    for change in &changes.moves {
        write_move(conn, change).await?;
    }
    for change in &changes.carries {
        write_carry(conn, change).await?;
    }
    for change in &changes.refunds {
        write_refund(conn, change).await?;
    }
    for change in &changes.payments {
        write_payment(conn, change).await?;
    }
    Ok(())
}
