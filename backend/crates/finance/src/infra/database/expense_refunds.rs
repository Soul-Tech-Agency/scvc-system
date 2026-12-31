/// The CTE `refunds`: the refunds of the company `$1`, reversed ones included, each with the
/// category, the supplier and the planting of what it lowers (ADR 0053 D8). Every report that
/// counts an expense by its date subtracts them by `refunded_on`.
macro_rules! expense_refunds {
    () => {
        "refunds AS (
           SELECT r.id, r.amount, r.refunded_on, r.reversed_at,
                  COALESCE(t.category_id, x.category_id,
                           CASE r.origin WHEN 'category' THEN r.origin_id END) AS category_id,
                  t.id AS title_id, t.partner_id,
                  COALESCE(t.planting_id, x.planting_id) AS planting_id,
                  COALESCE(t.origin = 'employee_payment', FALSE) AS employee_payment
           FROM finance.expense_refunds r
           LEFT JOIN finance.settlements s
             ON r.origin = 'settlement' AND s.id = r.origin_id AND s.company_id = r.company_id
           LEFT JOIN finance.titles t ON t.id = s.title_id AND t.company_id = r.company_id
           LEFT JOIN finance.transactions x
             ON r.origin = 'transaction' AND x.id = r.origin_id AND x.company_id = r.company_id
           WHERE r.company_id = $1
         )"
    };
}

/// The CTE `refunded`: what the live refunds from `$from` to `$to` lower in each category, without
/// the ones of an employee's pay when `$without_payroll`.
macro_rules! refunded_by_category {
    ($from:literal, $to:literal, $without_payroll:literal) => {
        concat!(
            "refunded AS MATERIALIZED (
               SELECT category_id, SUM(amount) AS amount FROM refunds
               WHERE reversed_at IS NULL AND refunded_on BETWEEN ",
            $from,
            " AND ",
            $to,
            " AND NOT (",
            $without_payroll,
            " AND employee_payment)
               GROUP BY category_id
             )"
        )
    };
}

/// The live refunds `r` with the expense category `c` each one lowers.
macro_rules! refunds_by_category {
    () => {
        "FROM refunds r
     JOIN finance.categories c ON c.id = r.category_id AND c.company_id = $1
     WHERE r.reversed_at IS NULL AND c.kind = 'expense'"
    };
}

macro_rules! is_payroll_refund {
    () => {
        "(r.employee_payment OR c.is_payroll)"
    };
}

pub(super) use {expense_refunds, is_payroll_refund, refunded_by_category, refunds_by_category};
