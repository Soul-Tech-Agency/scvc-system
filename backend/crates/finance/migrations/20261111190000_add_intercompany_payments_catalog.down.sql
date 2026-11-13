-- Refuses while any inter-company payment, settlement, transaction, title or system category
-- exists: the narrower CHECKs would refuse them and the rows would be lost.
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.intercompany_payments, finance.settlements, finance.transactions,
  finance.titles, finance.categories IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.intercompany_payments)
     OR EXISTS (SELECT 1 FROM finance.settlements WHERE kind = 'intercompany')
     OR EXISTS (SELECT 1 FROM finance.transactions WHERE origin = 'intercompany')
     OR EXISTS (SELECT 1 FROM finance.titles
                WHERE origin IN ('intercompany_receivable', 'intercompany_payable'))
     OR EXISTS (SELECT 1 FROM finance.categories
                WHERE system_key IN ('intercompany_receivable', 'intercompany_payable')) THEN
    RAISE EXCEPTION 'inter-company rows exist: finance (ADR 0025 S1-B) cannot be reverted';
  END IF;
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
  IF live IS DISTINCT FROM ARRAY['broker_commission', 'drying_cleaning_fee', 'freight', 'grain_purchase', 'grain_sale', 'intercompany_payable', 'intercompany_receivable', 'withheld_tax'] THEN
    RAISE EXCEPTION 'categories_system_key_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.categories DROP CONSTRAINT categories_system_key_check;
  EXECUTE 'ALTER TABLE finance.categories ADD CONSTRAINT categories_system_key_check CHECK (system_key IN (''grain_purchase'', ''grain_sale'', ''freight'', ''drying_cleaning_fee'', ''broker_commission'', ''withheld_tax''))';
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
  IF literals = ARRAY['intercompany_payable', 'intercompany_receivable', 'manual', 'payable'] THEN
    body := 'partner_id IS NOT NULL OR (kind = ''payable'' AND origin = ''manual'')';
  ELSIF literals = ARRAY['intercompany_payable', 'intercompany_receivable', 'manual', 'payable', 'receivable', 'sale'] THEN
    body := 'partner_id IS NOT NULL
      OR (kind = ''payable'' AND origin = ''manual'')
      OR (kind = ''receivable'' AND origin = ''sale'')';
  ELSE
    RAISE EXCEPTION 'titles_partner_check is not in a known shape (values %): %', literals, def;
  END IF;
  ALTER TABLE finance.titles DROP CONSTRAINT titles_partner_check;
  EXECUTE 'ALTER TABLE finance.titles ADD CONSTRAINT titles_partner_check CHECK (' || body || ')';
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
  IF live IS DISTINCT FROM ARRAY['brokerage', 'employee_payment', 'fixation', 'freight', 'input_purchase', 'intercompany_payable', 'intercompany_receivable', 'manual', 'monthly_withholding', 'purchase', 'sale', 'withdrawal'] THEN
    RAISE EXCEPTION 'titles_origin_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check;
  EXECUTE 'ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (origin IN (''manual'', ''purchase'', ''sale'', ''fixation'', ''withdrawal'', ''freight'', ''input_purchase'', ''brokerage'', ''monthly_withholding'', ''employee_payment''))';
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
  IF origins = ARRAY['intercompany', 'manual', 'settlement', 'transfer'] THEN
    list := '''manual'', ''settlement'', ''transfer''';
  ELSIF origins = ARRAY['credit_refund', 'customer_credit', 'intercompany', 'manual', 'settlement', 'transfer'] THEN
    list := '''manual'', ''settlement'', ''transfer'', ''customer_credit'', ''credit_refund''';
  ELSE
    RAISE EXCEPTION 'transactions_origin_check is not in a known shape (origins %): %', origins, def;
  END IF;
  ALTER TABLE finance.transactions DROP CONSTRAINT transactions_origin_check;
  EXECUTE 'ALTER TABLE finance.transactions ADD CONSTRAINT transactions_origin_check CHECK (origin IN (' || list || '))';
END $$;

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
  IF kinds = ARRAY['intercompany', 'offset', 'payment'] AND def NOT LIKE '%credit_use_id%' THEN
    body := '(kind = ''payment'' AND account_id IS NOT NULL AND offset_id IS NULL)
      OR (kind = ''offset'' AND account_id IS NULL AND offset_id IS NOT NULL
          AND interest = 0 AND discount = 0)';
  ELSIF kinds = ARRAY['credit', 'intercompany', 'offset', 'payment'] AND def LIKE '%credit_use_id%' THEN
    body := '(kind = ''payment'' AND account_id IS NOT NULL AND offset_id IS NULL AND credit_use_id IS NULL)
      OR (kind = ''offset'' AND account_id IS NULL AND offset_id IS NOT NULL AND credit_use_id IS NULL
          AND interest = 0 AND discount = 0)
      OR (kind = ''credit'' AND account_id IS NULL AND offset_id IS NULL AND credit_use_id IS NOT NULL
          AND interest = 0 AND discount = 0)';
  ELSE
    RAISE EXCEPTION 'settlements_kind_check is not in a known shape (kinds %): %', kinds, def;
  END IF;
  ALTER TABLE finance.settlements DROP CONSTRAINT settlements_kind_check;
  EXECUTE 'ALTER TABLE finance.settlements ADD CONSTRAINT settlements_kind_check CHECK (' || body || ')';
END $$;

ALTER TABLE finance.settlements DROP CONSTRAINT settlements_intercompany_payment_fkey;
ALTER TABLE finance.settlements DROP COLUMN intercompany_payment_id;
DROP TABLE finance.intercompany_payments;
