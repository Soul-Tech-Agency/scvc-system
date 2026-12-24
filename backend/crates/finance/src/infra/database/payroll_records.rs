/// The CTEs `payments` and `payroll_record_titles` of company `$1`: its payroll titles, and the
/// titles of the payments of one with another company's account, removed ones included. Shared by
/// `find_payroll_record_ids` and the documents' rules, so all follow the same one.
macro_rules! payroll_record_titles {
    () => {
        "payments AS (
           SELECT i.id, i.expense_company_id, i.payable_title_id, i.account_company_id,
                  i.receivable_title_id, i.transaction_id
           FROM finance.intercompany_payments i
           LEFT JOIN finance.settlements s
             ON s.id = i.settlement_id AND s.company_id = i.expense_company_id
           LEFT JOIN finance.payroll_titles p
             ON p.title_id = s.title_id AND p.company_id = s.company_id
           WHERE (i.expense_company_id = $1 OR i.account_company_id = $1)
             AND (p.title_id IS NOT NULL OR (i.settlement_id IS NOT NULL AND s.id IS NULL))
         ), payroll_record_titles AS (
           SELECT title_id FROM finance.payroll_titles WHERE company_id = $1
           UNION
           SELECT payable_title_id FROM payments WHERE expense_company_id = $1
           UNION
           SELECT receivable_title_id FROM payments WHERE account_company_id = $1
         )"
    };
}

/// The CTEs of company `$1`'s Folha restriction: `restricted_titles`, the payroll records and the
/// titles of the partners in the parameter given, and `restricted_documents`, the documents with
/// any link row, unlinked ones included, to one of them, and those of a purged payroll title.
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
           SELECT id FROM finance.documents WHERE company_id = $1 AND restricted_sticky
         )"
        )
    };
}

pub(super) use {payroll_record_titles, restricted_documents};
