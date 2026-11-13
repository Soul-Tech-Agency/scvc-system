-- ADR 0025 S1-B (Delta 3b, Delta 4): the payment that writes in two companies. Catalog only: the
-- new table, the settlements column with its FK NOT VALID, and each widened CHECK renamed, added
-- NOT VALID and the old one dropped. No table is scanned; 20261111200000 validates.
-- All five CHECKs are read and rewritten by content, never as fixed text (DBA Delta 8 C4, S1-B
-- C1, #71-B C3): settlements_kind_check, transactions_origin_check, titles_partner_check,
-- titles_origin_check and categories_system_key_check. Each DO block reads pg_get_constraintdef,
-- accepts only a known shape (the base, or for the first three the base plus ADR 0024/0012 train
-- B's credit kind, credit origins and sale-receivable branch), adds only the intercompany value or
-- branch on top, and raises on any other shape. The down takes back only its own.
SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
  name TEXT;
  rel TEXT;
BEGIN
  FOR rel, name IN VALUES
    ('finance.settlements', 'settlements_kind_check'),
    ('finance.transactions', 'transactions_origin_check'),
    ('finance.titles', 'titles_origin_check'),
    ('finance.titles', 'titles_partner_check'),
    ('finance.categories', 'categories_system_key_check')
  LOOP
    IF NOT EXISTS (
      SELECT 1 FROM pg_constraint
      WHERE conrelid = rel::regclass AND conname = name AND contype = 'c'
    ) THEN
      RAISE EXCEPTION '% is missing on % or not a CHECK', name, rel;
    END IF;
  END LOOP;
END $$;

CREATE TABLE finance.intercompany_payments (
  id                   UUID PRIMARY KEY,
  link_id              UUID,
  expense_company_id   UUID,
  settlement_id        UUID,
  payable_title_id     UUID,
  account_company_id   UUID,
  account_id           UUID,
  transaction_id       UUID,
  receivable_title_id  UUID,
  expense_company_name TEXT NOT NULL,
  account_company_name TEXT NOT NULL,
  account_name         TEXT NOT NULL,
  description          TEXT NOT NULL,
  net_amount           BIGINT NOT NULL CHECK (net_amount > 0),
  settled_on           DATE NOT NULL,
  created_by           UUID NOT NULL,
  created_at           TIMESTAMPTZ NOT NULL,
  deleted_at           TIMESTAMPTZ,
  deleted_by           UUID,
  CONSTRAINT intercompany_payments_expense_side CHECK (
    (expense_company_id IS NULL) = (settlement_id IS NULL)
    AND (expense_company_id IS NULL) = (payable_title_id IS NULL)),
  CONSTRAINT intercompany_payments_account_side CHECK (
    (account_company_id IS NULL) = (account_id IS NULL)
    AND (account_company_id IS NULL) = (transaction_id IS NULL)
    AND (account_company_id IS NULL) = (receivable_title_id IS NULL)),
  CONSTRAINT intercompany_payments_one_side CHECK (expense_company_id IS NOT NULL OR account_company_id IS NOT NULL),
  CONSTRAINT intercompany_payments_link CHECK (link_id IS NULL OR (expense_company_id IS NOT NULL AND account_company_id IS NOT NULL)),
  CONSTRAINT intercompany_payments_other CHECK (expense_company_id IS DISTINCT FROM account_company_id),
  CONSTRAINT intercompany_payments_deleted CHECK ((deleted_at IS NULL) = (deleted_by IS NULL))
);
CREATE UNIQUE INDEX intercompany_payments_settlement_uq  ON finance.intercompany_payments (settlement_id)       WHERE settlement_id IS NOT NULL;
CREATE UNIQUE INDEX intercompany_payments_transaction_uq ON finance.intercompany_payments (transaction_id)      WHERE transaction_id IS NOT NULL;
CREATE UNIQUE INDEX intercompany_payments_payable_uq     ON finance.intercompany_payments (payable_title_id)    WHERE payable_title_id IS NOT NULL;
CREATE UNIQUE INDEX intercompany_payments_receivable_uq  ON finance.intercompany_payments (receivable_title_id) WHERE receivable_title_id IS NOT NULL;
CREATE INDEX intercompany_payments_expense_list_idx ON finance.intercompany_payments (expense_company_id, settled_on DESC, id) WHERE expense_company_id IS NOT NULL;
CREATE INDEX intercompany_payments_account_list_idx ON finance.intercompany_payments (account_company_id, settled_on DESC, id) WHERE account_company_id IS NOT NULL;

ALTER TABLE finance.settlements ADD COLUMN intercompany_payment_id UUID;
ALTER TABLE finance.settlements
  ADD CONSTRAINT settlements_intercompany_payment_fkey FOREIGN KEY (intercompany_payment_id)
  REFERENCES finance.intercompany_payments (id) NOT VALID;

DO $$
DECLARE
  def TEXT;
  kinds TEXT[];
  body TEXT;
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.settlements'::regclass AND conname = 'settlements_kind_check';
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO kinds
  FROM regexp_matches(def, 'kind = ''([a-z_]+)''', 'g') AS m;
  IF kinds = ARRAY['offset', 'payment'] AND def NOT LIKE '%credit_use_id%' THEN
    body := '(kind = ''payment'' AND account_id IS NOT NULL AND offset_id IS NULL AND intercompany_payment_id IS NULL)
      OR (kind = ''offset'' AND account_id IS NULL AND offset_id IS NOT NULL AND intercompany_payment_id IS NULL
          AND interest = 0 AND discount = 0)
      OR (kind = ''intercompany'' AND account_id IS NULL AND offset_id IS NULL AND intercompany_payment_id IS NOT NULL)';
  ELSIF kinds = ARRAY['credit', 'offset', 'payment'] AND def LIKE '%credit_use_id%' THEN
    body := '(kind = ''payment'' AND account_id IS NOT NULL AND offset_id IS NULL AND credit_use_id IS NULL
          AND intercompany_payment_id IS NULL)
      OR (kind = ''offset'' AND account_id IS NULL AND offset_id IS NOT NULL AND credit_use_id IS NULL
          AND intercompany_payment_id IS NULL AND interest = 0 AND discount = 0)
      OR (kind = ''credit'' AND account_id IS NULL AND offset_id IS NULL AND credit_use_id IS NOT NULL
          AND intercompany_payment_id IS NULL AND interest = 0 AND discount = 0)
      OR (kind = ''intercompany'' AND account_id IS NULL AND offset_id IS NULL AND credit_use_id IS NULL
          AND intercompany_payment_id IS NOT NULL)';
  ELSE
    RAISE EXCEPTION 'settlements_kind_check is not in a known shape (kinds %): %', kinds, def;
  END IF;
  ALTER TABLE finance.settlements RENAME CONSTRAINT settlements_kind_check TO settlements_kind_check_old;
  EXECUTE 'ALTER TABLE finance.settlements ADD CONSTRAINT settlements_kind_check CHECK (' || body || ') NOT VALID';
  ALTER TABLE finance.settlements DROP CONSTRAINT settlements_kind_check_old;
END $$;

DO $$
DECLARE
  def TEXT;
  origins TEXT[];
  list TEXT;
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.transactions'::regclass AND conname = 'transactions_origin_check';
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO origins
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS m;
  IF origins = ARRAY['manual', 'settlement', 'transfer'] THEN
    list := '''manual'', ''settlement'', ''transfer'', ''intercompany''';
  ELSIF origins = ARRAY['credit_refund', 'customer_credit', 'manual', 'settlement', 'transfer'] THEN
    list := '''manual'', ''settlement'', ''transfer'', ''customer_credit'', ''credit_refund'', ''intercompany''';
  ELSE
    RAISE EXCEPTION 'transactions_origin_check is not in a known shape (origins %): %', origins, def;
  END IF;
  ALTER TABLE finance.transactions RENAME CONSTRAINT transactions_origin_check TO transactions_origin_check_old;
  EXECUTE 'ALTER TABLE finance.transactions ADD CONSTRAINT transactions_origin_check CHECK (origin IN (' || list || ')) NOT VALID';
  ALTER TABLE finance.transactions DROP CONSTRAINT transactions_origin_check_old;
END $$;

DO $$
DECLARE
  def TEXT;
  live TEXT[];
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.titles'::regclass AND conname = 'titles_origin_check';
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO live
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS m;
  IF live IS DISTINCT FROM ARRAY['brokerage', 'employee_payment', 'fixation', 'freight', 'input_purchase', 'manual', 'monthly_withholding', 'purchase', 'sale', 'withdrawal'] THEN
    RAISE EXCEPTION 'titles_origin_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.titles RENAME CONSTRAINT titles_origin_check TO titles_origin_check_old;
  EXECUTE 'ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (origin IN (''manual'', ''purchase'', ''sale'', ''fixation'', ''withdrawal'', ''freight'', ''input_purchase'', ''brokerage'', ''monthly_withholding'', ''employee_payment'', ''intercompany_receivable'', ''intercompany_payable'')) NOT VALID';
  ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check_old;
END $$;

DO $$
DECLARE
  def TEXT;
  literals TEXT[];
  body TEXT;
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.titles'::regclass AND conname = 'titles_partner_check';
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO literals
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS m;
  IF literals = ARRAY['manual', 'payable'] THEN
    body := 'partner_id IS NOT NULL
      OR (kind = ''payable'' AND origin = ''manual'')
      OR origin IN (''intercompany_receivable'', ''intercompany_payable'')';
  ELSIF literals = ARRAY['manual', 'payable', 'receivable', 'sale'] THEN
    body := 'partner_id IS NOT NULL
      OR (kind = ''payable'' AND origin = ''manual'')
      OR (kind = ''receivable'' AND origin = ''sale'')
      OR origin IN (''intercompany_receivable'', ''intercompany_payable'')';
  ELSE
    RAISE EXCEPTION 'titles_partner_check is not in a known shape (values %): %', literals, def;
  END IF;
  ALTER TABLE finance.titles RENAME CONSTRAINT titles_partner_check TO titles_partner_check_old;
  EXECUTE 'ALTER TABLE finance.titles ADD CONSTRAINT titles_partner_check CHECK (' || body || ') NOT VALID';
  ALTER TABLE finance.titles DROP CONSTRAINT titles_partner_check_old;
END $$;

DO $$
DECLARE
  def TEXT;
  live TEXT[];
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.categories'::regclass AND conname = 'categories_system_key_check';
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO live
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS m;
  IF live IS DISTINCT FROM ARRAY['broker_commission', 'drying_cleaning_fee', 'freight', 'grain_purchase', 'grain_sale', 'withheld_tax'] THEN
    RAISE EXCEPTION 'categories_system_key_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.categories RENAME CONSTRAINT categories_system_key_check TO categories_system_key_check_old;
  EXECUTE 'ALTER TABLE finance.categories ADD CONSTRAINT categories_system_key_check CHECK (system_key IN (''grain_purchase'', ''grain_sale'', ''freight'', ''drying_cleaning_fee'', ''broker_commission'', ''withheld_tax'', ''intercompany_receivable'', ''intercompany_payable'')) NOT VALID';
  ALTER TABLE finance.categories DROP CONSTRAINT categories_system_key_check_old;
END $$;
