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
