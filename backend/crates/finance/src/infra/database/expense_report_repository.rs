use std::collections::BTreeMap;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::expense_refunds::{expense_refunds, is_payroll_refund, refunds_by_category};
use super::figure_rules::{
    due_amount, entry_amount, is_advance_return, is_charged, is_payroll_title,
    manual_entries_by_category, retired_mark, settled_amount, settlements_by_category, still_owed,
};
use crate::application::repositories::traits::expense_report_repository::{
    ExpenseLine, ExpenseRange, ExpenseReportRepository,
};

const SETTLEMENTS: &str = concat!(
    "SELECT t.category_id,
            ",
    is_payroll_title!(),
    " AS payroll,
            t.partner_id,
            COALESCE(SUM(",
    settled_amount!(),
    ") FILTER (WHERE ",
    is_charged!(),
    "), 0)::bigint,
            COALESCE(SUM(",
    settled_amount!(),
    ") FILTER (WHERE s.kind = 'offset' AND o.purpose IS DISTINCT FROM 'paid_by_other'
              AND o.purpose IS DISTINCT FROM 'encontro' AND ",
    is_charged!(),
    "), 0)::bigint,
            COALESCE(SUM(",
    settled_amount!(),
    ") FILTER (WHERE o.purpose = 'paid_by_other'), 0)::bigint,
            COALESCE(SUM(",
    settled_amount!(),
    ")
              FILTER (WHERE o.purpose = 'creditor_forgave' AND o.deleted_at IS NULL), 0)::bigint,
            COALESCE(SUM(",
    settled_amount!(),
    ") FILTER (WHERE o.purpose = 'encontro'), 0)::bigint
     ",
    settlements_by_category!(),
    " AND s.settled_on BETWEEN $2 AND $3 AND t.kind = 'payable' AND c.kind = 'expense'
     GROUP BY 1, 2, 3"
);

const TRANSACTIONS: &str = concat!(
    "SELECT x.category_id, c.is_payroll, SUM(",
    entry_amount!(),
    ")::bigint
     ",
    manual_entries_by_category!(),
    " AND x.occurred_on BETWEEN $2 AND $3 AND (x.direction = 'out' OR ",
    is_advance_return!(),
    ") AND c.kind = 'expense'
     GROUP BY 1, 2"
);

/// ADR 0053 D8: a refund lowers the expense, and its supplier, on its own date.
const REFUNDS: &str = concat!(
    "WITH ",
    expense_refunds!(),
    " SELECT r.category_id, ",
    is_payroll_refund!(),
    " AS payroll, r.partner_id, SUM(r.amount)::bigint
      ",
    refunds_by_category!(),
    " AND r.refunded_on BETWEEN $2 AND $3
      GROUP BY 1, 2, 3"
);

pub(super) const INSTALLMENTS: &str = concat!(
    "SELECT t.category_id,
            ",
    is_payroll_title!(),
    " AS payroll,
            t.partner_id,
            SUM(",
    due_amount!(),
    ")::bigint
     FROM finance.installments i
     JOIN finance.titles t ON t.id = i.title_id
     JOIN finance.categories c ON c.id = t.category_id
     WHERE i.due_on BETWEEN $2 AND $3
       AND t.company_id = $1 AND t.deleted_at IS NULL AND t.kind = 'payable'
       AND c.kind = 'expense'",
    retired_mark!(),
    "
     GROUP BY 1, 2, 3"
);

type Key = (Uuid, bool, Option<Uuid>);
type Sums = (i64, i64, i64, i64, i64, i64);

pub struct PgExpenseReportRepository {
    pool: PgPool,
}

impl PgExpenseReportRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ExpenseReportRepository for PgExpenseReportRepository {
    async fn sums(
        &self,
        company_id: Uuid,
        range: ExpenseRange,
        with_due: bool,
    ) -> Result<Vec<ExpenseLine>, RepositoryError> {
        let mut lines: BTreeMap<Key, Sums> = BTreeMap::new();
        // `partner_id` is optional once #73 is merged: such a title goes to "Sem favorecido".
        let settled: Vec<(Uuid, bool, Option<Uuid>, i64, i64, i64, i64, i64)> =
            sqlx::query_as(SETTLEMENTS)
                .persistent(false)
                .bind(company_id)
                .bind(range.from)
                .bind(range.to)
                .fetch_all(&self.pool)
                .await?;
        for row in settled {
            let (
                category_id,
                payroll,
                payee_id,
                paid,
                offset_paid,
                paid_by_other,
                forgiven,
                netted,
            ) = row;
            let entry = lines.entry((category_id, payroll, payee_id)).or_default();
            entry.0 += paid;
            entry.1 += offset_paid;
            entry.3 += forgiven;
            entry.4 += paid_by_other;
            entry.5 += netted;
        }
        let manual: Vec<(Uuid, bool, i64)> = sqlx::query_as(TRANSACTIONS)
            .persistent(false)
            .bind(company_id)
            .bind(range.from)
            .bind(range.to)
            .fetch_all(&self.pool)
            .await?;
        for (category_id, payroll, paid) in manual {
            lines.entry((category_id, payroll, None)).or_default().0 += paid;
        }
        let refunded: Vec<(Uuid, bool, Option<Uuid>, i64)> = sqlx::query_as(REFUNDS)
            .persistent(false)
            .bind(company_id)
            .bind(range.from)
            .bind(range.to)
            .fetch_all(&self.pool)
            .await?;
        for (category_id, payroll, payee_id, amount) in refunded {
            lines.entry((category_id, payroll, payee_id)).or_default().0 -= amount;
        }
        if with_due {
            let due: Vec<(Uuid, bool, Option<Uuid>, i64)> =
                sqlx::query_as(sqlx::AssertSqlSafe(still_owed(INSTALLMENTS)))
                    .persistent(false)
                    .bind(company_id)
                    .bind(range.from)
                    .bind(range.to)
                    .fetch_all(&self.pool)
                    .await?;
            for (category_id, payroll, payee_id, amount) in due {
                lines.entry((category_id, payroll, payee_id)).or_default().2 += amount;
            }
        }
        Ok(lines
            .into_iter()
            .map(
                |(
                    (category_id, payroll, payee_id),
                    (paid, offset_paid, due, forgiven, paid_by_other, encontro_paid),
                )| {
                    ExpenseLine {
                        category_id,
                        payroll,
                        payee_id,
                        paid,
                        offset_paid,
                        due,
                        forgiven,
                        paid_by_other,
                        encontro_paid,
                    }
                },
            )
            .collect())
    }
}
