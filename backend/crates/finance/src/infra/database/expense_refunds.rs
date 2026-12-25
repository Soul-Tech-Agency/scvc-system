/// The CTE `refunds`: the refunds of the company `$1`, reversed ones included, each with the
/// category, the supplier and the planting of what it lowers (ADR 0053 D8). Every report that
/// counts an expense by its date subtracts them by `refunded_on`.
macro_rules! expense_refunds {
    () => {
        "refunds AS (
           SELECT r.id, r.amount, r.refunded_on, r.reversed_at,
                  COALESCE(t.category_id, x.category_id,
                           CASE r.origin WHEN 'category' THEN r.origin_id END) AS category_id,
                  t.partner_id, COALESCE(t.planting_id, x.planting_id) AS planting_id,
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

pub(super) use expense_refunds;
