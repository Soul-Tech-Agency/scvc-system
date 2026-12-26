SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.expense_refunds (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  origin      TEXT NOT NULL,
  origin_id   UUID NOT NULL,
  amount      BIGINT NOT NULL,
  refunded_on DATE NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  reversed_at TIMESTAMPTZ,
  CONSTRAINT expense_refunds_id_company_key UNIQUE (id, company_id),
  CONSTRAINT expense_refunds_origin_check CHECK (origin IN ('settlement', 'transaction', 'category')),
  CONSTRAINT expense_refunds_amount_check CHECK (amount > 0)
);
CREATE INDEX expense_refunds_company_date_idx ON finance.expense_refunds (company_id, refunded_on);
CREATE INDEX expense_refunds_origin_idx ON finance.expense_refunds (origin, origin_id);

CREATE FUNCTION finance.expense_refunds_check() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
BEGIN
  IF NOT (CASE NEW.origin
    WHEN 'settlement' THEN EXISTS (SELECT 1 FROM finance.settlements
      WHERE id = NEW.origin_id AND company_id = NEW.company_id AND deleted_at IS NULL)
    WHEN 'transaction' THEN EXISTS (SELECT 1 FROM finance.transactions
      WHERE id = NEW.origin_id AND company_id = NEW.company_id AND origin = 'manual'
        AND direction = 'out' AND deleted_at IS NULL)
    ELSE EXISTS (SELECT 1 FROM finance.categories
      WHERE id = NEW.origin_id AND company_id = NEW.company_id AND kind = 'expense') END) THEN
    RAISE EXCEPTION USING ERRCODE = 'SC003', MESSAGE = 'card_mismatch', DETAIL = TG_TABLE_NAME;
  END IF;
  RETURN NEW;
END
$$;

CREATE TRIGGER expense_refunds_check BEFORE INSERT ON finance.expense_refunds
  FOR EACH ROW EXECUTE FUNCTION finance.expense_refunds_check();
CREATE TRIGGER expense_refunds_append_only BEFORE UPDATE OR DELETE ON finance.expense_refunds
  FOR EACH ROW EXECUTE FUNCTION finance.card_append_only('reversed_at');
CREATE TRIGGER expense_refunds_append_only_truncate BEFORE TRUNCATE ON finance.expense_refunds
  FOR EACH STATEMENT EXECUTE FUNCTION finance.card_append_only();

-- ADR 0053 D5: the document of a bill's payment is restricted also when the bill ever had the
-- refund of a payroll title's purchase, whose purchase may be on another bill, or a charge or a
-- refund of a payroll category.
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
  ON c.id = charge.category_id AND c.company_id = l.company_id AND c.is_payroll;
