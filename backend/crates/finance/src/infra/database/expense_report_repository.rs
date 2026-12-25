use std::collections::BTreeMap;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::expense_refunds::expense_refunds;
use crate::application::repositories::traits::expense_report_repository::{
    ExpenseLine, ExpenseRange, ExpenseReportRepository,
};

const SETTLEMENTS: &str = "SELECT t.category_id,
            (t.origin = 'employee_payment' OR c.is_payroll) AS payroll,
            t.partner_id,
            COALESCE(SUM(s.amount + s.interest - s.discount) FILTER (WHERE
              o.purpose IS DISTINCT FROM 'creditor_forgave'
              AND o.purpose IS DISTINCT FROM 'not_charged'
              AND o.purpose IS DISTINCT FROM 'intercompany_not_charged'), 0)::bigint,
            COALESCE(SUM(s.amount + s.interest - s.discount) FILTER (WHERE s.kind = 'offset'
              AND o.purpose IS DISTINCT FROM 'creditor_forgave'
              AND o.purpose IS DISTINCT FROM 'not_charged'
              AND o.purpose IS DISTINCT FROM 'intercompany_not_charged'), 0)::bigint,
            COALESCE(SUM(s.amount + s.interest - s.discount)
              FILTER (WHERE o.purpose = 'creditor_forgave' AND o.deleted_at IS NULL), 0)::bigint
     FROM finance.settlements s
     JOIN finance.titles t ON t.id = s.title_id
     JOIN finance.categories c ON c.id = t.category_id
     LEFT JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
     WHERE s.company_id = $1 AND s.settled_on BETWEEN $2 AND $3 AND s.deleted_at IS NULL
       AND t.company_id = $1 AND t.deleted_at IS NULL AND t.kind = 'payable'
       AND c.kind = 'expense'
     GROUP BY 1, 2, 3";

const TRANSACTIONS: &str = "SELECT x.category_id, c.is_payroll, SUM(x.amount)::bigint
     FROM finance.transactions x
     JOIN finance.categories c ON c.id = x.category_id
     WHERE x.company_id = $1 AND x.occurred_on BETWEEN $2 AND $3 AND x.deleted_at IS NULL
       AND x.direction = 'out' AND x.origin = 'manual' AND c.kind = 'expense'
     GROUP BY 1, 2";

/// ADR 0053 D8: a refund lowers the expense, and its supplier, on its own date.
const REFUNDS: &str = concat!(
    "WITH ",
    expense_refunds!(),
    " SELECT r.category_id, (r.employee_payment OR c.is_payroll) AS payroll, r.partner_id,
             SUM(r.amount)::bigint
      FROM refunds r JOIN finance.categories c ON c.id = r.category_id
      WHERE r.reversed_at IS NULL AND r.refunded_on BETWEEN $2 AND $3 AND c.kind = 'expense'
      GROUP BY 1, 2, 3"
);

pub(super) const INSTALLMENTS: &str = "SELECT t.category_id,
            (t.origin = 'employee_payment' OR c.is_payroll) AS payroll,
            t.partner_id,
            SUM(i.amount)::bigint
     FROM finance.installments i
     JOIN finance.titles t ON t.id = i.title_id
     JOIN finance.categories c ON c.id = t.category_id
     WHERE i.due_on BETWEEN $2 AND $3
       AND t.company_id = $1 AND t.deleted_at IS NULL AND t.kind = 'payable'
       AND c.kind = 'expense'
     GROUP BY 1, 2, 3";

type Key = (Uuid, bool, Option<Uuid>);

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
        let mut lines: BTreeMap<Key, (i64, i64, i64, i64)> = BTreeMap::new();
        // `partner_id` is optional once #73 is merged: such a title goes to "Sem favorecido".
        let settled: Vec<(Uuid, bool, Option<Uuid>, i64, i64, i64)> = sqlx::query_as(SETTLEMENTS)
            .persistent(false)
            .bind(company_id)
            .bind(range.from)
            .bind(range.to)
            .fetch_all(&self.pool)
            .await?;
        for (category_id, payroll, payee_id, paid, offset_paid, forgiven) in settled {
            let entry = lines.entry((category_id, payroll, payee_id)).or_default();
            entry.0 += paid;
            entry.1 += offset_paid;
            entry.3 += forgiven;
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
            let due: Vec<(Uuid, bool, Option<Uuid>, i64)> = sqlx::query_as(INSTALLMENTS)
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
                |((category_id, payroll, payee_id), (paid, offset_paid, due, forgiven))| {
                    ExpenseLine {
                        category_id,
                        payroll,
                        payee_id,
                        paid,
                        offset_paid,
                        due,
                        forgiven,
                    }
                },
            )
            .collect())
    }
}
