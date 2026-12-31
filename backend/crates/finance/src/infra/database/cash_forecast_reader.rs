use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use super::credit_card_repository::company_bills;
use super::dashboard_queries::find_account_balance_total;
use super::figure_rules::{
    is_open, is_payroll_title, left_value, open_amount, open_titles_by_category, owed_mark,
    still_owed,
};
use crate::application::repositories::traits::cash_forecast_reader::{
    CashForecastReader, ForecastAmounts, ForecastFigures, ForecastPending,
};
use crate::enterprise::value_objects::title_kind::TitleKind;

/// The payable side has the credit cards' bills too, as `find_title_totals` (ADR 0053 D6).
pub(super) const OPEN_AMOUNTS: &str = concat!(
    "WITH undone AS (
       SELECT p.id FROM finance.purchases p
       WHERE p.company_id = $1 AND p.status IN ('canceled', 'reverted')
       UNION ALL
       SELECT s.id FROM finance.sales s
       WHERE s.company_id = $1 AND s.status IN ('canceled', 'reverted')
       UNION ALL
       SELECT a.id FROM finance.sale_allocations a
       JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
       WHERE a.company_id = $1 AND s.status IN ('canceled', 'reverted')
       UNION ALL
       SELECT w.id FROM finance.withdrawals w
       WHERE w.company_id = $1 AND w.status IN ('canceled', 'reverted')
       UNION ALL
       SELECT n.id FROM finance.input_purchases n
       WHERE n.company_id = $1 AND n.status IN ('canceled', 'reverted')
       UNION ALL
       SELECT n.freight_id FROM finance.input_purchases n
       WHERE n.company_id = $1 AND n.status IN ('canceled', 'reverted')
         AND n.freight_id IS NOT NULL
       UNION ALL
       SELECT m.id FROM finance.service_statements m
       WHERE m.company_id = $1 AND m.status = 'reversed'
       UNION ALL
       SELECT g.id FROM finance.waiver_shortfall_charges g
       WHERE g.company_id = $1 AND g.status = 'canceled'
     ), owed AS (
       SELECT t.kind, i.due_on, ",
    open_amount!(),
    " AS amount, ",
    is_payroll_title!(),
    " AS payroll, EXISTS (SELECT 1 FROM undone u WHERE u.id = t.origin_id) AS undone
       ",
    open_titles_by_category!(),
    " AND ",
    is_open!(),
    owed_mark!(),
    ")",
    company_bills!(),
    ", parts AS (
       SELECT i.kind, i.due_on, i.amount,
              CASE WHEN i.payroll AND NOT $4 THEN 'hidden' WHEN i.undone THEN 'undone'
                   WHEN i.due_on < $2 THEN 'overdue' ELSE 'due' END AS part
       FROM (SELECT kind, due_on, amount, payroll, undone FROM owed
             UNION ALL
             SELECT 'payable', due_on, open_amount, false, false FROM bills
             WHERE open_amount > 0) i
       WHERE i.due_on <= $3 OR i.undone
     )
     SELECT kind, part, CASE WHEN part = 'due' THEN due_on END, SUM(amount)::bigint
     FROM parts GROUP BY 1, 2, 3"
);

/// What each contract's advance takes off its open bills until `$3`, the first due first. A bill that
/// takes no deduction (`bills_to_deduct`) stays as it is.
const ADVANCES: &str = concat!(
    "WITH advanced AS (
       SELECT c.id, c.kind, SUM(v.amount::numeric - COALESCE(m.amount, 0)) AS balance
       FROM finance.contracts c
       JOIN finance.contract_advances v
         ON v.company_id = c.company_id AND v.contract_id = c.id AND v.reversed_at IS NULL
       LEFT JOIN (SELECT contract_advance_id, SUM(amount::numeric) AS amount
                  FROM finance.contract_advance_moves
                  WHERE company_id = $1 AND reversed_at IS NULL
                  GROUP BY contract_advance_id) m ON m.contract_advance_id = v.id
       WHERE c.company_id = $1
       GROUP BY c.id
       HAVING SUM(v.amount::numeric - COALESCE(m.amount, 0)) > 0
     ), bills AS (
       SELECT p.contract_id, 'purchase' AS origin, p.id AS origin_id
       FROM finance.purchases p JOIN advanced c ON c.id = p.contract_id AND c.kind = 'purchase'
       WHERE p.company_id = $1 AND p.status NOT IN ('canceled', 'reverted')
       UNION ALL
       SELECT s.contract_id, 'sale', s.id
       FROM finance.sales s JOIN advanced c ON c.id = s.contract_id AND c.kind = 'sale'
       WHERE s.company_id = $1 AND s.status NOT IN ('canceled', 'reverted')
       UNION ALL
       SELECT a.contract_id, 'sale_allocation', a.id
       FROM finance.sale_allocations a
       JOIN advanced c ON c.id = a.contract_id AND c.kind = 'sale'
       JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
       WHERE a.company_id = $1 AND a.ended_at IS NULL
         AND s.status NOT IN ('canceled', 'reverted')
       UNION ALL
       SELECT f.contract_id, 'fixation', f.id
       FROM finance.fixations f JOIN advanced c ON c.id = f.contract_id AND c.kind = 'sale'
       WHERE f.company_id = $1 AND EXISTS (
         SELECT 1 FROM finance.sale_items l
         JOIN finance.sales s ON s.id = l.sale_id AND s.company_id = f.company_id
         WHERE l.fixation_id = f.id AND s.status NOT IN ('canceled', 'reverted'))
     ), owed AS (
       SELECT t.kind, i.due_on, a.balance, ",
    open_amount!(),
    " AS amount,
              SUM(",
    open_amount!(),
    ") OVER (PARTITION BY a.id ORDER BY i.due_on, t.id, i.number) AS reached
       FROM bills b
       JOIN advanced a ON a.id = b.contract_id
       JOIN finance.titles t
         ON t.company_id = $1 AND t.origin = b.origin AND t.origin_id = b.origin_id
            AND t.deleted_at IS NULL
       JOIN finance.installments i ON i.title_id = t.id
       JOIN finance.categories c ON c.id = t.category_id AND c.company_id = t.company_id
       WHERE ",
    is_open!(),
    " AND ($4 OR NOT ",
    is_payroll_title!(),
    ")
         AND NOT EXISTS (SELECT 1 FROM finance.title_reimbursements r
                         WHERE r.title_id = t.id AND r.undone_at IS NULL)
     )
     SELECT kind, CASE WHEN due_on >= $2 THEN due_on END,
            SUM(LEAST(amount, balance - reached + amount))::bigint
     FROM owed WHERE due_on <= $3 AND balance > reached - amount
     GROUP BY 1, 2"
);

const PENDING: &str = concat!(
    "WITH moved AS (
       SELECT x.contract_id, SUM(x.quantity) AS quantity FROM (
         SELECT p.contract_id, i.quantity
         FROM finance.purchases p JOIN finance.purchase_items i ON i.purchase_id = p.id
         WHERE p.company_id = $1 AND p.status NOT IN ('canceled', 'reverted')
           AND p.contract_id IS NOT NULL
         UNION ALL
         SELECT a.contract_id, a.quantity
         FROM finance.sale_allocations a
         JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
         WHERE a.company_id = $1 AND a.ended_at IS NULL AND s.status <> 'canceled'
           AND (s.status <> 'reverted' OR a.quantity < s.quantity)
       ) x GROUP BY x.contract_id
     ), waiting AS (
       SELECT c.kind FROM finance.contracts c LEFT JOIN moved m ON m.contract_id = c.id
       WHERE c.company_id = $1 AND c.closed_at IS NULL AND c.deleted_at IS NULL
         AND (c.quantity - COALESCE(m.quantity, 0) > COALESCE(c.tolerated_missing, 0) OR ",
    left_value!("c"),
    " > COALESCE(c.tolerated_missing, 0))
     )
     SELECT (SELECT count(*) FROM finance.purchases p
             WHERE p.company_id = $1 AND p.status = 'pending'),
            (SELECT count(*) FROM finance.sales s
             WHERE s.company_id = $1 AND s.status = 'pending'),
            (SELECT count(*) FROM waiting WHERE kind = 'sale'),
            (SELECT count(*) FROM waiting WHERE kind = 'purchase'),
            (SELECT count(*) FROM finance.partner_credits c
             WHERE c.company_id = $1 AND c.amount > (
               SELECT COALESCE(SUM(m.amount), 0) FROM finance.partner_credit_moves m
               WHERE m.company_id = c.company_id AND m.partner_credit_id = c.id
                 AND m.reversed_at IS NULL))"
);

pub struct PgCashForecastReader {
    pool: PgPool,
}

impl PgCashForecastReader {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CashForecastReader for PgCashForecastReader {
    async fn read(
        &self,
        company_id: Uuid,
        today: NaiveDate,
        until: NaiveDate,
        sees_payroll: bool,
        sees_advances: bool,
    ) -> Result<ForecastFigures, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let mut figures = ForecastFigures {
            balance: find_account_balance_total(&mut tx, company_id, None)
                .await?
                .unwrap_or_default(),
            ..ForecastFigures::default()
        };
        let rows: Vec<(String, String, Option<NaiveDate>, i64)> =
            sqlx::query_as(sqlx::AssertSqlSafe(still_owed(OPEN_AMOUNTS)))
                .bind(company_id)
                .bind(today)
                .bind(until)
                .bind(sees_payroll)
                .fetch_all(&mut *tx)
                .await?;
        for (kind, part, due_on, amount) in rows {
            let amounts = match (part.as_str(), due_on) {
                ("hidden", _) => {
                    figures.payroll_hidden = true;
                    continue;
                }
                (_, Some(due_on)) => figures.due.entry(due_on).or_default(),
                ("undone", _) => &mut figures.undone,
                _ => &mut figures.overdue,
            };
            match kind.parse::<TitleKind>().map_err(corrupt)? {
                TitleKind::Receivable => amounts.receivable = amount,
                TitleKind::Payable => amounts.payable = amount,
            }
        }
        if sees_advances {
            let rows: Vec<(String, Option<NaiveDate>, i64)> = sqlx::query_as(ADVANCES)
                .bind(company_id)
                .bind(today)
                .bind(until)
                .bind(sees_payroll)
                .fetch_all(&mut *tx)
                .await?;
            for (kind, due_on, amount) in rows {
                let amounts = match due_on {
                    Some(due_on) => figures.due.entry(due_on).or_default(),
                    None => &mut figures.overdue,
                };
                match kind.parse::<TitleKind>().map_err(corrupt)? {
                    TitleKind::Receivable => {
                        amounts.receivable -= amount;
                        figures.advances.receivable += amount;
                    }
                    TitleKind::Payable => {
                        amounts.payable -= amount;
                        figures.advances.payable += amount;
                    }
                }
            }
            figures
                .due
                .retain(|_, amounts| *amounts != ForecastAmounts::default());
        }
        let (purchases, sales, contracts_to_deliver, contracts_to_receive, customer_credits) =
            sqlx::query_as::<_, (i64, i64, i64, i64, i64)>(PENDING)
                .bind(company_id)
                .fetch_one(&mut *tx)
                .await?;
        figures.pending = ForecastPending {
            purchases,
            sales,
            contracts_to_deliver,
            contracts_to_receive,
            customer_credits,
        };
        tx.commit().await?;
        Ok(figures)
    }
}
