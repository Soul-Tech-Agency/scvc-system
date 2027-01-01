use crate::application::usecases::reversal::UNDONE_LEFT_ZERO_ACTIVE;

/// Without the credit cards' own accounts: what a card owes is in its bills (ADR 0053 D11).
macro_rules! counted_accounts {
    () => {
        "SELECT n.id, n.name, n.opening_balance, n.opening_on, n.deleted_at
         FROM finance.accounts n
         WHERE n.company_id = $1
           AND NOT EXISTS (SELECT 1 FROM finance.credit_cards k WHERE k.account_id = n.id)"
    };
}

macro_rules! is_card_with_bills {
    ($account:literal) => {
        concat!(
            "EXISTS (SELECT 1 FROM finance.credit_cards k
                     JOIN finance.accounts n ON n.id = k.account_id AND n.deleted_at IS NULL
                     WHERE k.company_id = $1 AND k.account_id = ",
            $account,
            "::uuid)"
        )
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

/// The bills of the operations of the company undone after a part of them was settled, but the ones
/// owed to who paid them: what is left of these nobody owes (user, FIN-P3). A fixation's bill counts
/// only when every load it priced was undone.
macro_rules! undone_bills {
    () => {
        "SELECT b.id FROM finance.titles b
         WHERE b.company_id = $1 AND b.deleted_at IS NULL AND b.reversed_by_offset_id IS NULL
           AND (b.origin, b.origin_id) IN (
             SELECT 'purchase', p.id FROM finance.purchases p
             WHERE p.company_id = $1 AND p.status = 'reverted'
             UNION ALL
             SELECT 'sale', s.id FROM finance.sales s
             WHERE s.company_id = $1 AND s.status = 'reverted'
             UNION ALL
             SELECT 'sale_allocation', a.id FROM finance.sale_allocations a
             JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
             WHERE a.company_id = $1 AND s.status = 'reverted'
             UNION ALL
             SELECT 'withdrawal', w.id FROM finance.withdrawals w
             WHERE w.company_id = $1 AND w.status = 'reverted'
             UNION ALL
             SELECT 'input_purchase', n.id FROM finance.input_purchases n
             WHERE n.company_id = $1 AND n.status = 'reverted'
             UNION ALL
             SELECT 'freight', n.freight_id FROM finance.input_purchases n
             WHERE n.company_id = $1 AND n.status <> 'registered' AND n.freight_id IS NOT NULL
             UNION ALL
             SELECT 'fixation', l.fixation_id FROM finance.sale_items l
             JOIN finance.sales s ON s.id = l.sale_id
             WHERE s.company_id = $1 AND l.fixation_id IS NOT NULL
             GROUP BY l.fixation_id
             HAVING bool_or(s.status = 'reverted')
                AND bool_and(s.status IN ('canceled', 'reverted')))
           AND EXISTS (SELECT 1 FROM finance.installments d
                       WHERE d.title_id = b.id AND d.settled > COALESCE((
                         SELECT SUM(e.amount) FROM finance.settlements e
                         JOIN finance.offsets f ON f.id = e.offset_id AND f.company_id = e.company_id
                         WHERE e.company_id = $1 AND e.title_id = d.title_id
                           AND e.installment_number = d.number AND e.deleted_at IS NULL
                           AND f.deleted_at IS NULL AND f.purpose = 'reversal'), 0))
           AND NOT EXISTS (SELECT 1 FROM finance.title_reimbursements m
                           WHERE m.title_id = b.id AND m.undone_at IS NULL)"
    };
}

/// Where a query over the bills `t` leaves out the ones of [`undone_bills`], once
/// `UNDONE_LEFT_ZERO_ACTIVE`: until then it is only a comment.
macro_rules! owed_mark {
    () => {
        " /* still owed */"
    };
}

/// Where a query over the bills `t` leaves out the ones closed by a reversal, once
/// `UNDONE_LEFT_ZERO_ACTIVE`: until then it is only a comment.
macro_rules! retired_mark {
    () => {
        " /* retired too */"
    };
}

/// What the installment `i` of the bill `t` counts when it is due: its amount or, of one of
/// [`undone_bills`], once `UNDONE_LEFT_ZERO_ACTIVE`, only what was paid or received, never what was
/// forgiven or not charged.
macro_rules! due_amount {
    () => {
        "i.amount /* due */"
    };
}

pub(super) fn still_owed(sql: &str) -> String {
    if UNDONE_LEFT_ZERO_ACTIVE {
        without_undone(sql)
    } else {
        sql.to_string()
    }
}

pub(super) fn without_undone(sql: &str) -> String {
    sql.replace(
        owed_mark!(),
        concat!(" AND NOT t.id IN (", undone_bills!(), ")"),
    )
    .replace(retired_mark!(), " AND t.reversed_by_offset_id IS NULL")
    .replace(
        due_amount!(),
        concat!(
            "CASE WHEN t.id IN (",
            undone_bills!(),
            ") THEN i.settled - COALESCE((
                SELECT SUM(w.amount) FROM finance.settlements w
                JOIN finance.offsets f ON f.id = w.offset_id AND f.company_id = w.company_id
                WHERE w.company_id = $1 AND w.title_id = i.title_id
                  AND w.installment_number = i.number AND w.deleted_at IS NULL
                  AND f.purpose IN ('not_charged', 'creditor_forgave', 'intercompany_not_charged')
              ), 0) ELSE i.amount END"
        ),
    )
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

/// An advance on a contract moved its money, and counts, on its own day: what it takes off a bill
/// later is not money again.
macro_rules! is_charged {
    () => {
        "o.purpose IS DISTINCT FROM 'creditor_forgave'
              AND o.purpose IS DISTINCT FROM 'not_charged'
              AND o.purpose IS DISTINCT FROM 'intercompany_not_charged'
              AND o.purpose IS DISTINCT FROM 'contract_advance'
              AND o.purpose IS DISTINCT FROM 'reversal'"
    };
}

/// What the company's reversals took from each installment: never settled money (ADR 0042 D2.R 1).
macro_rules! reversed_shares {
    () => {
        "(SELECT s.title_id, s.installment_number, SUM(s.amount) AS amount
          FROM finance.offsets o
          JOIN finance.settlements s ON s.offset_id = o.id AND s.company_id = o.company_id
          WHERE o.company_id = $1 AND o.purpose = 'reversal'
            AND o.deleted_at IS NULL AND s.deleted_at IS NULL
          GROUP BY s.title_id, s.installment_number)"
    };
}

/// What the withheld amount of the row `w` has on each guide, as `piece`: its own, which it names or
/// is the month's first (`NULL`), and the parts on others. One line per guide, adding up to
/// `w.amount`.
macro_rules! withheld_pieces {
    () => {
        " CROSS JOIN LATERAL (
            SELECT w.guide_title_id, w.amount - on_others.amount AS amount
            FROM (SELECT count(*) AS parts, COALESCE(SUM(h.amount), 0)::bigint AS amount
                  FROM finance.purchase_withholding_parts h
                  WHERE h.purchase_id = w.purchase_id AND h.tax_id = w.tax_id) on_others
            WHERE on_others.parts = 0 OR w.amount > on_others.amount
            UNION ALL
            SELECT h.guide_title_id, h.amount
            FROM finance.purchase_withholding_parts h
            WHERE h.purchase_id = w.purchase_id AND h.tax_id = w.tax_id
          ) piece"
    };
}

/// What the company's encontros de contas settled of each installment: part of `settled`, and no
/// money.
macro_rules! encontro_shares {
    () => {
        "(SELECT s.title_id, s.installment_number, SUM(s.amount) AS amount
          FROM finance.offsets o
          JOIN finance.settlements s ON s.offset_id = o.id AND s.company_id = o.company_id
          WHERE o.company_id = $1 AND o.purpose = 'encontro'
            AND o.deleted_at IS NULL AND s.deleted_at IS NULL
          GROUP BY s.title_id, s.installment_number)"
    };
}

/// Of the title `t`, what it never costs (its discounts and what was forgiven, not charged or
/// reversed) and, apart, the interest paid on it. One row per title: joined to the installments,
/// the settlements would repeat. An encontro, a barter, a credit or an advance is how the title was
/// paid, so it takes nothing off.
macro_rules! title_adjustments {
    () => {
        "CROSS JOIN LATERAL (
           SELECT COALESCE(SUM(s.discount), 0)
                  + COALESCE(SUM(s.amount) FILTER (WHERE o.purpose IN
                      ('not_charged', 'creditor_forgave', 'intercompany_not_charged',
                       'reversal')), 0) AS taken_off,
                  COALESCE(SUM(s.interest), 0) AS interest
           FROM finance.settlements s
           LEFT JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
           WHERE s.company_id = $1 AND s.title_id = t.id AND s.deleted_at IS NULL
         ) adjusted"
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

/// Whether the entry `x` gave back what was left of a contract's advance: it goes against the
/// direction of its category, and takes from it.
macro_rules! is_advance_return {
    () => {
        "EXISTS (SELECT 1 FROM finance.contract_advance_moves given
                  WHERE given.company_id = x.company_id AND given.transaction_id = x.id
                    AND given.reversed_at IS NULL)"
    };
}

/// What the entry `x` adds to its category.
macro_rules! entry_amount {
    () => {
        concat!(
            "(CASE WHEN ",
            is_advance_return!(),
            " THEN -x.amount ELSE x.amount END)"
        )
    };
}

/// What is left of the customers' credits: money in the company's accounts that is theirs (FIN-22).
macro_rules! open_credits {
    () => {
        "(COALESCE((SELECT SUM(c.amount) FROM finance.partner_credits c
                    WHERE c.company_id = $1), 0)
          - COALESCE((SELECT SUM(m.amount) FROM finance.partner_credit_moves m
                      WHERE m.company_id = $1 AND m.reversed_at IS NULL), 0))"
    };
}

/// What a contract by value still lacks, in cents: 0 when it is complete or by quantity.
macro_rules! left_value {
    ($contract:literal) => {
        concat!(
            "CASE WHEN ",
            $contract,
            ".agreed_value IS NULL THEN 0 ELSE GREATEST(",
            $contract,
            ".agreed_value - CASE ",
            $contract,
            ".kind
               WHEN 'purchase' THEN (
                 SELECT COALESCE(SUM(i.value), 0) FROM finance.purchases p
                 JOIN finance.purchase_items i ON i.purchase_id = p.id
                 WHERE p.company_id = $1 AND p.contract_id = ",
            $contract,
            ".id AND p.status NOT IN ('canceled', 'reverted'))
               ELSE (
                 SELECT COALESCE(SUM(i.value), 0) FROM finance.sale_allocations a
                 JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
                 JOIN finance.sale_items i ON i.allocation_id = a.id
                 WHERE a.company_id = $1 AND a.contract_id = ",
            $contract,
            ".id AND a.ended_at IS NULL AND s.status <> 'canceled'
                   AND (s.status <> 'reverted' OR a.quantity < s.quantity))
               END, 0) END"
        )
    };
}

pub(super) use {
    account_balance, counted_accounts, counted_purchases, counted_sales, due_amount,
    encontro_shares, entry_amount, is_advance_return, is_card_with_bills, is_charged, is_open,
    is_outside, is_own_category, is_past_due, is_payroll_title, left_value,
    manual_entries_by_category, open_amount, open_credits, open_titles_by_category, owed_mark,
    retired_mark, reversed_shares, settled_amount, settlements_by_category, title_adjustments,
    undone_bills, withheld_pieces,
};
