-- ADR 0053 D5 and D10, slice C5: the document of a bill's payment is restricted also when the bill
-- ever had what another company paid, or was refunded, of a payroll title.
SET LOCAL lock_timeout = '5s';

CREATE OR REPLACE VIEW finance.restricted_documents AS
SELECT DISTINCT l.company_id, l.document_id
FROM finance.document_links l
LEFT JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = l.company_id
JOIN finance.payroll_titles p
  ON p.title_id = COALESCE(l.title_id, s.title_id) AND p.company_id = l.company_id
UNION
SELECT d.company_id, d.id AS document_id
FROM finance.documents d
WHERE d.restricted_sticky
UNION
SELECT l.company_id, l.document_id
FROM finance.document_links l
JOIN finance.card_bill_payments y
  ON y.id = l.card_bill_payment_id AND y.company_id = l.company_id
JOIN finance.card_installments i ON i.bill_id = y.bill_id
JOIN finance.card_entries e ON e.id = i.entry_id
JOIN finance.transactions x ON x.id = e.transaction_id AND x.origin = 'settlement'
JOIN finance.settlements s ON s.id = x.origin_id AND s.company_id = l.company_id
JOIN finance.payroll_titles p ON p.title_id = s.title_id AND p.company_id = l.company_id
UNION
SELECT l.company_id, l.document_id
FROM finance.document_links l
JOIN finance.card_bill_payments y
  ON y.id = l.card_bill_payment_id AND y.company_id = l.company_id
JOIN finance.card_installments i ON i.bill_id = y.bill_id
JOIN finance.card_entries e ON e.id = i.entry_id
JOIN finance.transactions x ON x.id = e.transaction_id AND x.origin = 'card_refund'
JOIN finance.expense_refunds r
  ON r.id = x.origin_id AND r.company_id = l.company_id AND r.origin = 'settlement'
JOIN finance.settlements s ON s.id = r.origin_id AND s.company_id = l.company_id
JOIN finance.payroll_titles p ON p.title_id = s.title_id AND p.company_id = l.company_id
UNION
SELECT l.company_id, l.document_id
FROM finance.document_links l
JOIN finance.card_bill_payments y
  ON y.id = l.card_bill_payment_id AND y.company_id = l.company_id
JOIN finance.card_installments i ON i.bill_id = y.bill_id
JOIN finance.card_entries e ON e.id = i.entry_id
JOIN finance.transactions x ON x.id = e.transaction_id AND x.origin = 'manual'
JOIN finance.categories c
  ON c.id = x.category_id AND c.company_id = l.company_id AND c.is_payroll
UNION
SELECT l.company_id, l.document_id
FROM finance.document_links l
JOIN finance.card_bill_payments y
  ON y.id = l.card_bill_payment_id AND y.company_id = l.company_id
JOIN finance.card_installments i ON i.bill_id = y.bill_id
JOIN finance.card_entries e ON e.id = i.entry_id
JOIN finance.transactions x ON x.id = e.transaction_id AND x.origin = 'card_refund'
JOIN finance.expense_refunds r
  ON r.id = x.origin_id AND r.company_id = l.company_id AND r.origin = 'category'
JOIN finance.categories c
  ON c.id = r.origin_id AND c.company_id = l.company_id AND c.is_payroll
UNION
SELECT l.company_id, l.document_id
FROM finance.document_links l
JOIN finance.card_bill_payments y
  ON y.id = l.card_bill_payment_id AND y.company_id = l.company_id
JOIN finance.card_installments i ON i.bill_id = y.bill_id
JOIN finance.card_entries e ON e.id = i.entry_id
JOIN finance.transactions x ON x.id = e.transaction_id AND x.origin = 'card_refund'
JOIN finance.expense_refunds r
  ON r.id = x.origin_id AND r.company_id = l.company_id AND r.origin = 'transaction'
JOIN finance.transactions charge ON charge.id = r.origin_id AND charge.company_id = l.company_id
JOIN finance.categories c
  ON c.id = charge.category_id AND c.company_id = l.company_id AND c.is_payroll
UNION
SELECT l.company_id, l.document_id
FROM finance.document_links l
JOIN finance.card_bill_payments y
  ON y.id = l.card_bill_payment_id AND y.company_id = l.company_id
JOIN finance.card_installments i ON i.bill_id = y.bill_id
JOIN finance.card_entries e ON e.id = i.entry_id
JOIN finance.transactions x ON x.id = e.transaction_id AND x.origin = 'intercompany'
JOIN finance.intercompany_payments pay
  ON pay.id = x.origin_id AND pay.account_company_id = l.company_id
LEFT JOIN finance.settlements s
  ON s.id = pay.settlement_id AND s.company_id = pay.expense_company_id
LEFT JOIN finance.payroll_titles p ON p.title_id = s.title_id AND p.company_id = s.company_id
WHERE pay.payroll IS NOT FALSE OR p.title_id IS NOT NULL;
