use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use sqlx::PgConnection;
use uuid::Uuid;

use super::corrupt;
use super::credit_card_repository::company_bills;
use super::dashboard_queries::{AccountProblem, HarvestTradeTotals, TradedTotals};
use super::expense_refunds::{expense_refunds, is_payroll_refund, refunds_by_category};
use super::figure_rules::{
    account_balance, counted_accounts, counted_purchases, counted_sales, entry_amount,
    is_advance_return, is_card_with_bills, is_charged, is_open, is_outside, is_own_category,
    is_past_due, is_payroll_title, manual_entries_by_category, open_amount,
    open_titles_by_category, owed_mark, settled_amount, settlements_by_category, still_owed,
    title_adjustments,
};
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::title_kind::TitleKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountMonth {
    pub month: NaiveDate,
    pub money_in: i64,
    pub money_out: i64,
    pub balance: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountMonths {
    pub months: Vec<AccountMonth>,
    pub dated_ahead: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountBalance {
    pub id: Uuid,
    pub name: String,
    pub balance: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenSchedule {
    pub overdue_to_30_days: i64,
    pub overdue_31_to_60_days: i64,
    pub overdue_61_to_90_days: i64,
    pub overdue_over_90_days: i64,
    pub by_month: BTreeMap<NaiveDate, i64>,
    pub later: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenByDue {
    pub receivable: OpenSchedule,
    pub payable: OpenSchedule,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CategoryAmount {
    pub month: NaiveDate,
    pub payroll: bool,
    pub amount: i64,
    /// The part of `amount` settled by an encontro de contas.
    pub encontro: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryMonths {
    pub id: Uuid,
    pub name: String,
    pub kind: CategoryKind,
    pub is_payroll: bool,
    pub outside: bool,
    pub amounts: Vec<CategoryAmount>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartnerAmount {
    pub partner_id: Option<Uuid>,
    pub amount: i64,
    /// The part of `amount` settled by an encontro de contas; 0 where the amount is what is open.
    pub encontro: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryOpen {
    pub id: Uuid,
    pub name: String,
    pub amount: i64,
}

pub(super) const ACCOUNT_MONTHS: &str = concat!(
    "WITH months AS (
       SELECT m::date AS month, (m + interval '1 month')::date AS next
       FROM generate_series($3::date::timestamp, $4::date::timestamp - interval '1 month',
                            interval '1 month') m
     ), counted AS (
       SELECT a.id, a.opening_balance, a.opening_on FROM (",
    counted_accounts!(),
    ") a
       WHERE $2::uuid IS NULL OR (a.id = $2 AND a.deleted_at IS NULL)
     ), moved AS (
       SELECT CASE WHEN t.occurred_on >= $3 THEN date_trunc('month', t.occurred_on)::date END
                AS month,
              SUM(CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END) AS net,
              SUM(t.amount) FILTER (WHERE t.direction = 'in' AND other.id IS NULL) AS money_in,
              SUM(t.amount) FILTER (WHERE t.direction = 'out' AND other.id IS NULL) AS money_out
       FROM finance.transactions t
       JOIN counted a ON a.id = t.account_id
       LEFT JOIN finance.transactions other
         ON t.origin = 'transfer' AND t.occurred_on >= $3
        AND other.company_id = $1 AND other.origin = 'transfer'
        AND other.origin_id = t.origin_id AND other.id <> t.id
        AND other.deleted_at IS NULL AND other.account_id IN (SELECT id FROM counted)
       WHERE t.company_id = $1 AND t.deleted_at IS NULL AND t.occurred_on < $4
       GROUP BY 1
     )
     SELECT m.month,
            COALESCE((SELECT v.money_in FROM moved v WHERE v.month = m.month), 0)::bigint,
            COALESCE((SELECT v.money_out FROM moved v WHERE v.month = m.month), 0)::bigint,
            ((SELECT SUM(a.opening_balance) FROM counted a WHERE a.opening_on < m.next)
             + COALESCE((SELECT SUM(v.net) FROM moved v
                         WHERE v.month IS NULL OR v.month <= m.month), 0))::bigint,
            (SELECT count(*) FROM counted),
            EXISTS (SELECT 1 FROM counted a WHERE a.opening_on >= $4)
              OR EXISTS (SELECT 1 FROM finance.transactions t JOIN counted a ON a.id = t.account_id
                         WHERE t.company_id = $1 AND t.deleted_at IS NULL AND t.occurred_on >= $4),
            ",
    is_card_with_bills!("$2"),
    "
     FROM months m ORDER BY m.month"
);

pub(super) const ACCOUNT_BALANCES: &str = concat!(
    "SELECT a.id, a.name, (",
    account_balance!(),
    ")::bigint
     FROM (",
    counted_accounts!(),
    ") a
     WHERE a.deleted_at IS NULL
     ORDER BY a.name, a.id"
);

/// The payable side has the credit cards' bills too, as `find_title_totals` (ADR 0053 D6).
pub(super) const OPEN_BY_DUE: &str = concat!(
    "WITH owed AS (
       SELECT t.kind, i.due_on, ",
    open_amount!(),
    " AS amount
       FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id
       WHERE t.company_id = $1 AND t.deleted_at IS NULL AND ",
    is_open!(),
    owed_mark!(),
    ")",
    company_bills!(),
    " SELECT i.kind,
            CASE WHEN ",
    is_past_due!("$2"),
    " THEN 'overdue' WHEN i.due_on >= $3 THEN 'later' ELSE 'month' END,
            CASE WHEN i.due_on >= $2 AND i.due_on < $3
                 THEN date_trunc('month', i.due_on)::date END,
            CASE WHEN i.due_on >= $2 THEN 0 WHEN $2 - i.due_on <= 30 THEN 30
                 WHEN $2 - i.due_on <= 60 THEN 60 WHEN $2 - i.due_on <= 90 THEN 90 ELSE 91 END,
            SUM(i.amount)::bigint
     FROM (SELECT * FROM owed
           UNION ALL
           SELECT 'payable', due_on, open_amount FROM bills WHERE open_amount > 0) i
     GROUP BY 1, 2, 3, 4"
);

pub(super) const CATEGORIES_BY_MONTH: &str = concat!(
    "WITH ",
    expense_refunds!(),
    ", parts AS (
       SELECT date_trunc('month', s.settled_on)::date AS month, t.category_id, ",
    is_payroll_title!(),
    " AS payroll, SUM(",
    settled_amount!(),
    ") AS amount,
          COALESCE(SUM(",
    settled_amount!(),
    ") FILTER (WHERE o.purpose = 'encontro'), 0) AS encontro
       ",
    settlements_by_category!(),
    " AND s.settled_on >= $2 AND s.settled_on < $3
         AND ($4::text IS NULL OR c.kind = $4) AND ($5::uuid IS NULL OR c.id = $5)
         AND t.kind = CASE c.kind WHEN 'expense' THEN 'payable' ELSE 'receivable' END
         AND ",
    is_charged!(),
    "
       GROUP BY 1, 2, 3
       UNION ALL
       SELECT date_trunc('month', x.occurred_on)::date, x.category_id, c.is_payroll, SUM(",
    entry_amount!(),
    "), 0
       ",
    manual_entries_by_category!(),
    " AND x.occurred_on >= $2 AND x.occurred_on < $3
         AND ($4::text IS NULL OR c.kind = $4) AND ($5::uuid IS NULL OR c.id = $5)
         AND (x.direction = CASE c.kind WHEN 'expense' THEN 'out' ELSE 'in' END OR ",
    is_advance_return!(),
    ")
       GROUP BY 1, 2, 3
       UNION ALL
       SELECT date_trunc('month', r.refunded_on)::date, r.category_id, ",
    is_payroll_refund!(),
    ", -SUM(r.amount), 0
       ",
    refunds_by_category!(),
    " AND r.refunded_on >= $2 AND r.refunded_on < $3
         AND ($4::text IS NULL OR c.kind = $4) AND ($5::uuid IS NULL OR c.id = $5)
       GROUP BY 1, 2, 3
     ), sums AS (
       SELECT month, category_id, payroll, SUM(amount)::bigint AS amount,
              SUM(encontro)::bigint AS encontro
       FROM parts GROUP BY 1, 2, 3
     )
     SELECT c.id, c.name, c.kind, c.is_payroll,
            ",
    is_outside!(),
    ",
            v.month, v.payroll, v.amount, v.encontro
     FROM finance.categories c LEFT JOIN sums v ON v.category_id = c.id
     WHERE c.company_id = $1
       AND CASE WHEN $5::uuid IS NULL THEN v.month IS NOT NULL
                ELSE c.id = $5 AND c.deleted_at IS NULL END
       AND ((",
    is_own_category!(),
    ") OR ($5::uuid IS NULL AND v.payroll))
     ORDER BY c.name, c.id, v.month, v.payroll"
);

pub(super) const PAID_BY_PARTNER: &str = concat!(
    "WITH ",
    expense_refunds!(),
    " SELECT partner_id, SUM(amount)::bigint, SUM(encontro)::bigint FROM (
       SELECT t.partner_id, SUM(",
    settled_amount!(),
    ") AS amount,
          COALESCE(SUM(",
    settled_amount!(),
    ") FILTER (WHERE o.purpose = 'encontro'), 0) AS encontro
       ",
    settlements_by_category!(),
    " AND s.settled_on >= $2 AND s.settled_on < $3
         AND t.kind = 'payable' AND c.kind = 'expense'
         AND ",
    is_charged!(),
    " AND NOT ",
    is_payroll_title!(),
    " AND NOT ",
    is_outside!(),
    " AND ",
    is_own_category!(),
    "
       GROUP BY 1
       UNION ALL
       SELECT NULL::uuid, SUM(",
    entry_amount!(),
    "), 0
       ",
    manual_entries_by_category!(),
    " AND x.occurred_on >= $2 AND x.occurred_on < $3
         AND (x.direction = 'out' OR ",
    is_advance_return!(),
    ") AND c.kind = 'expense' AND NOT c.is_payroll
         AND NOT ",
    is_outside!(),
    " AND ",
    is_own_category!(),
    "
       HAVING count(*) > 0
       UNION ALL
       SELECT r.partner_id, -SUM(r.amount), 0
       ",
    refunds_by_category!(),
    " AND r.refunded_on >= $2 AND r.refunded_on < $3
         AND NOT ",
    is_payroll_refund!(),
    " AND NOT ",
    is_outside!(),
    " AND ",
    is_own_category!(),
    "
       GROUP BY 1
     ) parts
     GROUP BY 1"
);

pub(super) const OPEN_BY_PARTNER: &str = concat!(
    "SELECT COALESCE((SELECT r.partner_id FROM finance.title_reimbursements r
                      WHERE r.title_id = t.id AND r.installment_number = i.number
                        AND r.undone_at IS NULL), t.partner_id), SUM(",
    open_amount!(),
    ")::bigint
     ",
    open_titles_by_category!(),
    " AND t.kind = $2 AND ",
    is_open!(),
    owed_mark!(),
    " AND NOT ",
    is_payroll_title!(),
    "
     GROUP BY 1"
);

pub(super) const PAYABLE_BY_CATEGORY: &str = concat!(
    "SELECT c.id, c.name, SUM(",
    open_amount!(),
    ")::bigint
     ",
    open_titles_by_category!(),
    " AND t.kind = 'payable' AND ",
    is_open!(),
    owed_mark!(),
    " AND NOT ",
    is_payroll_title!(),
    "
     GROUP BY 1, 2"
);

pub(super) const BOUGHT_BY_PRODUCER: &str = concat!(
    "SELECT p.producer_id, SUM(i.quantity)::bigint
       ",
    counted_purchases!(),
    " AND p.product_id = $2 AND p.purchased_on >= $3 AND p.purchased_on < $4
     GROUP BY 1"
);

pub(super) const SOLD_BY_BUYER: &str = concat!(
    "SELECT s.buyer_id, SUM(i.quantity)::bigint
       ",
    counted_sales!(),
    " AND s.product_id = $2 AND s.sold_on >= $3 AND s.sold_on < $4
     GROUP BY 1"
);

pub(super) const INPUT_PURCHASES_BY_MONTH: &str =
    "SELECT date_trunc('month', p.purchased_on)::date, SUM(
         (SELECT COALESCE(SUM(i.cost), 0) FROM finance.input_purchase_items i
          WHERE i.input_purchase_id = p.id)
         + CASE WHEN p.freight_id IS NULL THEN COALESCE(p.freight_value, 0) ELSE 0 END
       )::bigint
     FROM finance.input_purchases p
     WHERE p.company_id = $1 AND p.status = 'registered'
       AND p.purchased_on >= $2 AND p.purchased_on < $3
     GROUP BY 1
     ORDER BY 1";

pub(super) const TOTALS_OF_PLANTINGS: &str = concat!(
    "WITH ",
    expense_refunds!(),
    " SELECT expense.planting_id, SUM(expense.amount)::bigint
     FROM (
       SELECT t.planting_id, SUM(i.amount) - adjusted.taken_off AS amount, ",
    is_payroll_title!(),
    " AS payroll
       FROM finance.titles t
       JOIN finance.installments i ON i.title_id = t.id
       LEFT JOIN finance.categories c ON c.id = t.category_id
       ",
    title_adjustments!(),
    "
       WHERE t.company_id = $1 AND t.planting_id = ANY($2) AND t.deleted_at IS NULL
       GROUP BY t.planting_id, t.id, c.is_payroll, adjusted.taken_off
       UNION ALL
       SELECT x.planting_id, x.amount, c.is_payroll
       FROM finance.transactions x
       LEFT JOIN finance.categories c ON c.id = x.category_id
       WHERE x.company_id = $1 AND x.planting_id = ANY($2) AND x.deleted_at IS NULL
         AND x.origin = 'manual'
       UNION ALL
       SELECT r.planting_id, -r.amount, ",
    is_payroll_refund!(),
    "
       FROM refunds r
       LEFT JOIN finance.categories c ON c.id = r.category_id
       WHERE r.planting_id = ANY($2) AND r.reversed_at IS NULL
     ) expense
     WHERE $3 OR expense.payroll IS NOT TRUE
     GROUP BY 1"
);

pub(super) const WITHDRAWN_BY_MONTH: &str = "SELECT date_trunc('month', w.withdrawn_on)::date,
            CASE WHEN w.status = 'canceled' THEN w.movement_id END,
            SUM(w.quantity)::bigint
     FROM finance.withdrawals w
     WHERE w.company_id = $1 AND w.product_id = $2 AND ($3::uuid IS NULL OR w.harvest_id = $3)
       AND w.withdrawn_on >= $4 AND w.withdrawn_on < $5 AND w.status <> 'reverted'
     GROUP BY 1, 2";

pub(super) const TRADES_BY_MONTH: &str = concat!(
    "SELECT date_trunc('month', traded_on)::date, bought, SUM(quantity)::bigint,
            COALESCE(SUM(quantity) FILTER (WHERE value IS NOT NULL), 0)::bigint,
            COALESCE(SUM(value), 0)::bigint
     FROM (
       SELECT p.purchased_on AS traded_on, true AS bought, i.quantity, i.value
       ",
    counted_purchases!(),
    " AND p.product_id = $2 AND ($3::uuid IS NULL OR p.harvest_id = $3)
         AND p.purchased_on >= $4 AND p.purchased_on < $5
       UNION ALL
       SELECT s.sold_on, false, i.quantity, i.value
       ",
    counted_sales!(),
    " AND s.product_id = $2 AND ($3::uuid IS NULL OR s.harvest_id = $3)
         AND s.sold_on >= $4 AND s.sold_on < $5
     ) trades
     GROUP BY 1, 2
     ORDER BY 1, 2"
);

pub(super) const BOARD_PRICES_BY_MONTH: &str = "SELECT price.price_per_sack
     FROM unnest($3::timestamptz[]) WITH ORDINALITY AS month (ends_at, number)
     LEFT JOIN LATERAL (
       SELECT b.price_per_sack FROM finance.board_prices b
       WHERE b.company_id = $1 AND b.product_id = $2
         AND b.effective_at < month.ends_at AND b.effective_at <= $4
       ORDER BY b.effective_at DESC, b.id DESC
       LIMIT 1
     ) price ON true
     ORDER BY month.number";

type AccountMonthRow = (NaiveDate, i64, i64, Option<i64>, i64, bool, bool);

type CategoryRow = (
    Uuid,
    String,
    String,
    bool,
    bool,
    Option<NaiveDate>,
    Option<bool>,
    Option<i64>,
    Option<i64>,
);

pub async fn find_account_months(
    conn: &mut PgConnection,
    company_id: Uuid,
    account_id: Option<Uuid>,
    from: NaiveDate,
    until: NaiveDate,
) -> Result<Result<AccountMonths, AccountProblem>, RepositoryError> {
    let rows: Vec<AccountMonthRow> = sqlx::query_as(ACCOUNT_MONTHS)
        .persistent(false)
        .bind(company_id)
        .bind(account_id)
        .bind(from)
        .bind(until)
        .fetch_all(conn)
        .await?;
    let (accounts, dated_ahead, has_bills) = rows.first().map_or(
        (0, false, false),
        |(_, _, _, _, accounts, ahead, has_bills)| (*accounts, *ahead, *has_bills),
    );
    let found = AccountMonths {
        dated_ahead,
        months: rows
            .into_iter()
            .map(|(month, money_in, money_out, balance, ..)| AccountMonth {
                month,
                money_in,
                money_out,
                balance,
            })
            .collect(),
    };
    Ok(AccountProblem::of(account_id, accounts, has_bills).map(|()| found))
}

pub async fn find_account_balances(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<AccountBalance>, RepositoryError> {
    let rows: Vec<(Uuid, String, i64)> = sqlx::query_as(ACCOUNT_BALANCES)
        .bind(company_id)
        .fetch_all(conn)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, balance)| AccountBalance { id, name, balance })
        .collect())
}

pub async fn find_open_by_due(
    conn: &mut PgConnection,
    company_id: Uuid,
    today: NaiveDate,
    until: NaiveDate,
) -> Result<OpenByDue, RepositoryError> {
    let rows: Vec<(String, String, Option<NaiveDate>, i32, i64)> =
        sqlx::query_as(sqlx::AssertSqlSafe(still_owed(OPEN_BY_DUE)))
            .bind(company_id)
            .bind(today)
            .bind(until)
            .fetch_all(conn)
            .await?;
    let mut open = OpenByDue::default();
    for (kind, part, month, days_late, amount) in rows {
        let schedule = match kind.parse::<TitleKind>().map_err(corrupt)? {
            TitleKind::Receivable => &mut open.receivable,
            TitleKind::Payable => &mut open.payable,
        };
        match (part.as_str(), month, days_late) {
            (_, Some(month), _) => {
                schedule.by_month.insert(month, amount);
            }
            ("later", ..) => schedule.later = amount,
            (_, _, 30) => schedule.overdue_to_30_days = amount,
            (_, _, 60) => schedule.overdue_31_to_60_days = amount,
            (_, _, 90) => schedule.overdue_61_to_90_days = amount,
            _ => schedule.overdue_over_90_days = amount,
        }
    }
    Ok(open)
}

pub async fn find_categories_by_month(
    conn: &mut PgConnection,
    company_id: Uuid,
    kind: CategoryKind,
    from: NaiveDate,
    until: NaiveDate,
) -> Result<Vec<CategoryMonths>, RepositoryError> {
    category_months(conn, company_id, Some(kind), None, from, until).await
}

pub async fn find_category_by_month(
    conn: &mut PgConnection,
    company_id: Uuid,
    category_id: Uuid,
    from: NaiveDate,
    until: NaiveDate,
) -> Result<Option<CategoryMonths>, RepositoryError> {
    let found = category_months(conn, company_id, None, Some(category_id), from, until).await?;
    Ok(found.into_iter().next())
}

/// What was paid to each supplier, as in the expense report; `None` has the entries without one.
pub async fn find_paid_by_partner(
    conn: &mut PgConnection,
    company_id: Uuid,
    from: NaiveDate,
    until: NaiveDate,
) -> Result<Vec<PartnerAmount>, RepositoryError> {
    let rows: Vec<(Option<Uuid>, i64, i64)> = sqlx::query_as(PAID_BY_PARTNER)
        .persistent(false)
        .bind(company_id)
        .bind(from)
        .bind(until)
        .fetch_all(conn)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(partner_id, amount, encontro)| PartnerAmount {
            partner_id,
            amount,
            encontro,
        })
        .collect())
}

/// What is open with each partner, without the payroll titles.
pub async fn find_open_by_partner(
    conn: &mut PgConnection,
    company_id: Uuid,
    kind: TitleKind,
) -> Result<Vec<PartnerAmount>, RepositoryError> {
    let rows: Vec<(Option<Uuid>, i64)> =
        sqlx::query_as(sqlx::AssertSqlSafe(still_owed(OPEN_BY_PARTNER)))
            .persistent(false)
            .bind(company_id)
            .bind(kind.as_str())
            .fetch_all(conn)
            .await?;
    Ok(partner_amounts(rows))
}

/// What is open to pay in each category, without the payroll titles.
pub async fn find_payable_by_category(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<CategoryOpen>, RepositoryError> {
    let rows: Vec<(Uuid, String, i64)> =
        sqlx::query_as(sqlx::AssertSqlSafe(still_owed(PAYABLE_BY_CATEGORY)))
            .persistent(false)
            .bind(company_id)
            .fetch_all(conn)
            .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, amount)| CategoryOpen { id, name, amount })
        .collect())
}

/// What was bought and sold of one product in each month with a trade, in one harvest or, with
/// `None`, in every harvest and in none; counted as in `find_harvest_trade_totals`.
pub async fn find_trades_by_month(
    conn: &mut PgConnection,
    company_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    from: NaiveDate,
    until: NaiveDate,
) -> Result<BTreeMap<NaiveDate, HarvestTradeTotals>, RepositoryError> {
    let rows: Vec<(NaiveDate, bool, i64, i64, i64)> = sqlx::query_as(TRADES_BY_MONTH)
        .persistent(false)
        .bind(company_id)
        .bind(product_id)
        .bind(harvest_id)
        .bind(from)
        .bind(until)
        .fetch_all(conn)
        .await?;
    let mut months: BTreeMap<NaiveDate, HarvestTradeTotals> = BTreeMap::new();
    for (month, bought, quantity, priced_quantity, priced_value) in rows {
        let trades = months.entry(month).or_default();
        let side = if bought {
            &mut trades.bought
        } else {
            &mut trades.sold
        };
        *side = TradedTotals {
            quantity: quantity.into(),
            priced_quantity: priced_quantity.into(),
            priced_value: priced_value.into(),
        };
    }
    Ok(months)
}

/// The lousa in effect just before each of `ends`, and never one that starts after `now`.
pub async fn find_board_prices_by_month(
    conn: &mut PgConnection,
    company_id: Uuid,
    product_id: Uuid,
    ends: &[DateTime<Utc>],
    now: DateTime<Utc>,
) -> Result<Vec<Option<i64>>, RepositoryError> {
    Ok(sqlx::query_scalar(BOARD_PRICES_BY_MONTH)
        .bind(company_id)
        .bind(product_id)
        .bind(ends)
        .bind(now)
        .fetch_all(conn)
        .await?)
}

/// The grams of a product bought from each producer, of the purchases `find_trades_by_month` counts.
pub async fn find_bought_by_producer(
    conn: &mut PgConnection,
    company_id: Uuid,
    product_id: Uuid,
    from: NaiveDate,
    until: NaiveDate,
) -> Result<Vec<PartnerAmount>, RepositoryError> {
    let rows: Vec<(Option<Uuid>, i64)> = sqlx::query_as(BOUGHT_BY_PRODUCER)
        .persistent(false)
        .bind(company_id)
        .bind(product_id)
        .bind(from)
        .bind(until)
        .fetch_all(conn)
        .await?;
    Ok(partner_amounts(rows))
}

/// The grams of a product sold to each buyer; `None` has the sales without one.
pub async fn find_sold_by_buyer(
    conn: &mut PgConnection,
    company_id: Uuid,
    product_id: Uuid,
    from: NaiveDate,
    until: NaiveDate,
) -> Result<Vec<PartnerAmount>, RepositoryError> {
    let rows: Vec<(Option<Uuid>, i64)> = sqlx::query_as(SOLD_BY_BUYER)
        .persistent(false)
        .bind(company_id)
        .bind(product_id)
        .bind(from)
        .bind(until)
        .fetch_all(conn)
        .await?;
    Ok(partner_amounts(rows))
}

/// The cents of the input purchases that stand, of each month with one.
pub async fn find_input_purchases_by_month(
    conn: &mut PgConnection,
    company_id: Uuid,
    from: NaiveDate,
    until: NaiveDate,
) -> Result<Vec<(NaiveDate, i64)>, RepositoryError> {
    Ok(sqlx::query_as(INPUT_PURCHASES_BY_MONTH)
        .persistent(false)
        .bind(company_id)
        .bind(from)
        .bind(until)
        .fetch_all(conn)
        .await?)
}

/// The cents of the expenses `find_planting_expenses` lists, of each plantio with one; the payroll
/// ones only `with_payroll`.
pub async fn find_totals_of_plantings(
    conn: &mut PgConnection,
    company_id: Uuid,
    planting_ids: &[Uuid],
    with_payroll: bool,
) -> Result<Vec<(Uuid, i64)>, RepositoryError> {
    Ok(sqlx::query_as(TOTALS_OF_PLANTINGS)
        .persistent(false)
        .bind(company_id)
        .bind(planting_ids)
        .bind(with_payroll)
        .fetch_all(conn)
        .await?)
}

/// The grams of a product withdrawn in each month. A withdrawal `Canceled` comes on its own, with
/// its movement: its charge was canceled or its exit reversed, and only `inventory` tells which.
/// One `Reverted` was reversed for certain, so it is not here.
pub async fn find_withdrawn_by_month(
    conn: &mut PgConnection,
    company_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    from: NaiveDate,
    until: NaiveDate,
) -> Result<Vec<(NaiveDate, Option<Uuid>, i64)>, RepositoryError> {
    Ok(sqlx::query_as(WITHDRAWN_BY_MONTH)
        .persistent(false)
        .bind(company_id)
        .bind(product_id)
        .bind(harvest_id)
        .bind(from)
        .bind(until)
        .fetch_all(conn)
        .await?)
}

fn partner_amounts(rows: Vec<(Option<Uuid>, i64)>) -> Vec<PartnerAmount> {
    rows.into_iter()
        .map(|(partner_id, amount)| PartnerAmount {
            partner_id,
            amount,
            encontro: 0,
        })
        .collect()
}

async fn category_months(
    conn: &mut PgConnection,
    company_id: Uuid,
    kind: Option<CategoryKind>,
    category_id: Option<Uuid>,
    from: NaiveDate,
    until: NaiveDate,
) -> Result<Vec<CategoryMonths>, RepositoryError> {
    let rows: Vec<CategoryRow> = sqlx::query_as(CATEGORIES_BY_MONTH)
        .persistent(false)
        .bind(company_id)
        .bind(from)
        .bind(until)
        .bind(kind.map(|kind| kind.as_str()))
        .bind(category_id)
        .fetch_all(conn)
        .await?;
    let mut categories: Vec<CategoryMonths> = Vec::new();
    for (id, name, kind, is_payroll, outside, month, payroll, amount, encontro) in rows {
        if categories.last().is_none_or(|last| last.id != id) {
            categories.push(CategoryMonths {
                id,
                name,
                kind: kind.parse().map_err(corrupt)?,
                is_payroll,
                outside,
                amounts: Vec::new(),
            });
        }
        if let (Some(category), Some(month), Some(payroll), Some(amount)) =
            (categories.last_mut(), month, payroll, amount)
        {
            category.amounts.push(CategoryAmount {
                month,
                payroll,
                amount,
                encontro: encontro.unwrap_or(0),
            });
        }
    }
    Ok(categories)
}
