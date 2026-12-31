/// The CTEs `payments` and `payroll_record_titles` of company `$1`: its payroll titles, and the
/// titles of the payments of one with another company's account and of their refunds, removed ones
/// included. Shared by `find_payroll_record_ids` and the documents' rules, so all follow the same
/// one (`is_payroll_payment!`).
macro_rules! payroll_record_titles {
    () => {
        concat!(
            "payments AS (
           SELECT pay.id, pay.expense_company_id, pay.payable_title_id, pay.account_company_id,
                  pay.receivable_title_id
           FROM finance.intercompany_payments pay
           WHERE (pay.expense_company_id = $1 OR pay.account_company_id = $1)
             AND ",
            is_payroll_payment!(),
            "
         ), payroll_record_titles AS (
           SELECT title_id FROM finance.payroll_titles WHERE company_id = $1
           UNION
           SELECT payable_title_id FROM payments WHERE expense_company_id = $1
           UNION
           SELECT receivable_title_id FROM payments WHERE account_company_id = $1
           UNION
           SELECT r.expense_receivable_id FROM payments
           JOIN finance.intercompany_refunds r ON r.payment_id = payments.id
           WHERE r.expense_company_id = $1 AND r.expense_receivable_id IS NOT NULL
           UNION
           SELECT r.account_payable_id FROM payments
           JOIN finance.intercompany_refunds r ON r.payment_id = payments.id
           WHERE r.account_company_id = $1 AND r.account_payable_id IS NOT NULL
         )"
        )
    };
}

/// Whether the title in the alias given is of a payroll payment with another company's account, or
/// of its refund (`is_payroll_payment!`). No other title matches a payment.
macro_rules! is_intercompany_payroll_title {
    ($title:literal) => {
        concat!(
            "EXISTS (SELECT 1 FROM finance.intercompany_payments pay
                     WHERE pay.id = CASE
                             WHEN ",
            $title,
            ".origin IN ('intercompany_receivable', 'intercompany_payable') THEN ",
            $title,
            ".origin_id
                             WHEN ",
            $title,
            ".origin IN ('intercompany_refund_receivable', 'intercompany_refund_payable') THEN
                               (SELECT r.payment_id FROM finance.intercompany_refunds r
                                WHERE r.id = ",
            $title,
            ".origin_id)
                           END
                       AND ",
            is_payroll_payment!(),
            ")"
        )
    };
}

/// The CTEs of company `$1`'s Folha restriction: `restricted_titles`, the payroll records and the
/// titles of the partners in the parameter given, and `restricted_documents`, the documents with
/// any link row, unlinked ones included, to one of them or to a payment of a credit card's bill
/// with the payroll in it (`bill_has_payroll!`), and those of a purged payroll title.
macro_rules! restricted_documents {
    ($hidden_partners:literal) => {
        concat!(
            payroll_record_titles!(),
            ", restricted_titles AS (
           SELECT title_id FROM payroll_record_titles
           UNION
           SELECT id FROM finance.titles WHERE company_id = $1 AND partner_id = ANY(",
            $hidden_partners,
            "::uuid[])
         ), restricted_documents AS (
           SELECT l.document_id
           FROM restricted_titles t
           JOIN finance.document_links l ON l.title_id = t.title_id
           WHERE l.company_id = $1
           UNION
           SELECT l.document_id
           FROM restricted_titles t
           JOIN finance.settlements s ON s.title_id = t.title_id AND s.company_id = $1
           JOIN finance.document_links l ON l.settlement_id = s.id
           WHERE l.company_id = $1
           UNION
           SELECT l.document_id
           FROM finance.document_links l
           JOIN finance.card_bill_payments y
             ON y.id = l.card_bill_payment_id AND y.company_id = $1
           WHERE l.company_id = $1 AND ",
            bill_has_payroll!("y.bill_id"),
            "
           UNION
           SELECT id FROM finance.documents WHERE company_id = $1 AND restricted_sticky
         )"
        )
    };
}

pub(super) use {is_intercompany_payroll_title, payroll_record_titles, restricted_documents};
