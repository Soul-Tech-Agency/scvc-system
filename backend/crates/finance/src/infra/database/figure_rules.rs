/// A credit card with bills is not money: what it owes is in `GET /payables` (ADR 0053 D11).
macro_rules! counted_accounts {
    () => {
        "SELECT id, name, opening_balance, opening_on, deleted_at
         FROM finance.accounts WHERE company_id = $1
           AND id NOT IN (SELECT k.account_id FROM finance.credit_cards k WHERE k.company_id = $1)"
    };
}

macro_rules! account_balance {
    () => {
        "a.opening_balance + COALESCE((
              SELECT SUM(CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END)
              FROM finance.transactions t
              WHERE t.account_id = a.id AND t.deleted_at IS NULL), 0)"
    };
}

macro_rules! open_amount {
    () => {
        "i.amount - i.settled"
    };
}

macro_rules! is_open {
    () => {
        "i.settled < i.amount"
    };
}

macro_rules! is_past_due {
    ($today:literal) => {
        concat!("i.due_on < ", $today)
    };
}

macro_rules! settled_amount {
    () => {
        "s.amount + s.interest - s.discount"
    };
}

macro_rules! is_charged {
    () => {
        "o.purpose IS DISTINCT FROM 'creditor_forgave'
              AND o.purpose IS DISTINCT FROM 'not_charged'
              AND o.purpose IS DISTINCT FROM 'intercompany_not_charged'"
    };
}

macro_rules! is_payroll_title {
    () => {
        "(t.origin = 'employee_payment' OR c.is_payroll)"
    };
}

macro_rules! is_own_category {
    () => {
        "c.system_key IS DISTINCT FROM 'intercompany_receivable'
              AND c.system_key IS DISTINCT FROM 'intercompany_payable'"
    };
}

macro_rules! is_outside {
    () => {
        "COALESCE(c.system_key IN ('grain_purchase', 'withheld_tax'), false)"
    };
}

macro_rules! open_titles_by_category {
    () => {
        "FROM finance.titles t
     JOIN finance.installments i ON i.title_id = t.id
     JOIN finance.categories c ON c.id = t.category_id AND c.company_id = t.company_id
     WHERE t.company_id = $1 AND t.deleted_at IS NULL"
    };
}

macro_rules! settlements_by_category {
    () => {
        "FROM finance.settlements s
     JOIN finance.titles t ON t.id = s.title_id
     JOIN finance.categories c ON c.id = t.category_id AND c.company_id = t.company_id
     LEFT JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
     WHERE s.company_id = $1 AND s.deleted_at IS NULL
       AND t.company_id = $1 AND t.deleted_at IS NULL"
    };
}

macro_rules! counted_purchases {
    () => {
        "FROM finance.purchases p
       JOIN finance.purchase_items i ON i.purchase_id = p.id AND i.line = 1
       WHERE p.company_id = $1 AND p.status NOT IN ('canceled', 'reverted')"
    };
}

macro_rules! counted_sales {
    () => {
        "FROM finance.sales s
       JOIN finance.sale_items i ON i.sale_id = s.id
       WHERE s.company_id = $1 AND s.status NOT IN ('canceled', 'reverted')"
    };
}

macro_rules! manual_entries_by_category {
    () => {
        "FROM finance.transactions x
     JOIN finance.categories c ON c.id = x.category_id AND c.company_id = x.company_id
     WHERE x.company_id = $1 AND x.deleted_at IS NULL AND x.origin = 'manual'"
    };
}

pub(super) use {
    account_balance, counted_accounts, counted_purchases, counted_sales, is_charged, is_open,
    is_outside, is_own_category, is_past_due, is_payroll_title, manual_entries_by_category,
    open_amount, open_titles_by_category, settled_amount, settlements_by_category,
};
