SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.expense_refunds IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.expense_refunds) THEN
    RAISE EXCEPTION 'finance.expense_refunds holds refunds: roll forward';
  END IF;
END $$;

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
JOIN finance.payroll_titles p ON p.title_id = s.title_id AND p.company_id = l.company_id;

DROP TABLE finance.expense_refunds;
DROP FUNCTION finance.expense_refunds_check();
