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

ALTER TABLE finance.categories DROP CONSTRAINT categories_system_key_check;
ALTER TABLE finance.categories ADD CONSTRAINT categories_system_key_check CHECK (
  system_key IN ('grain_purchase', 'grain_sale', 'freight', 'drying_cleaning_fee',
                 'broker_commission', 'withheld_tax')
);

ALTER TABLE finance.titles DROP CONSTRAINT titles_partner_check;
ALTER TABLE finance.titles ADD CONSTRAINT titles_partner_check
  CHECK (partner_id IS NOT NULL OR (kind = 'payable' AND origin = 'manual'));

ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check;
ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (
  origin IN ('manual', 'purchase', 'sale', 'fixation', 'withdrawal', 'freight', 'input_purchase',
             'brokerage', 'monthly_withholding', 'employee_payment')
);

ALTER TABLE finance.transactions DROP CONSTRAINT transactions_origin_check;
ALTER TABLE finance.transactions ADD CONSTRAINT transactions_origin_check CHECK (
  origin IN ('manual', 'settlement', 'transfer')
);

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
