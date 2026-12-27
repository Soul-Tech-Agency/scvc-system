-- #149: a contract may have an agreed value in reais instead of a quantity, and a sale contract a
-- price at the lousa of the day. Only loosens and widens; no row changes. The empty quantity was
-- approved by the user on 2026-12-27.
SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
  pricing_values TEXT[];
  premium_values TEXT[];
BEGIN
  SELECT array_agg(v[1] ORDER BY n) INTO pricing_values
  FROM pg_constraint c,
       regexp_matches(pg_get_constraintdef(c.oid), '''([a-z_]+)''', 'g') WITH ORDINALITY AS m (v, n)
  WHERE c.conrelid = 'finance.contracts'::regclass AND c.conname = 'contracts_pricing_check';
  SELECT array_agg(v[1] ORDER BY n) INTO premium_values
  FROM pg_constraint c,
       regexp_matches(pg_get_constraintdef(c.oid), '''([a-z_]+)''', 'g') WITH ORDINALITY AS m (v, n)
  WHERE c.conrelid = 'finance.contracts'::regclass
    AND c.conname = 'contracts_premium_pricing_check';
  IF pricing_values IS DISTINCT FROM ARRAY['fixed', 'to_be_fixed']
     OR premium_values IS DISTINCT FROM ARRAY['purchase', 'to_be_fixed'] THEN
    RAISE EXCEPTION 'the checks of finance.contracts are not in a known shape: % and %',
      pricing_values, premium_values;
  END IF;
  IF EXISTS (
    SELECT 1 FROM finance.contracts
    WHERE quantity IS NULL
       OR pricing NOT IN ('fixed', 'to_be_fixed')
       OR (premium IS NOT NULL) <> (kind = 'purchase' AND pricing = 'to_be_fixed')
  ) THEN
    RAISE EXCEPTION 'finance.contracts has rows the new checks would refuse';
  END IF;
END $$;

ALTER TABLE finance.contracts
  ADD COLUMN agreed_value BIGINT,
  ALTER COLUMN quantity DROP NOT NULL;

ALTER TABLE finance.contracts
  DROP CONSTRAINT contracts_pricing_check,
  DROP CONSTRAINT contracts_premium_pricing_check,
  ADD CONSTRAINT contracts_pricing_check
    CHECK (pricing IN ('fixed', 'to_be_fixed', 'board_price')) NOT VALID,
  ADD CONSTRAINT contracts_premium_pricing_check
    CHECK ((premium IS NOT NULL) = ((kind = 'purchase' AND pricing = 'to_be_fixed')
                                    OR (kind = 'sale' AND pricing = 'board_price'))) NOT VALID,
  ADD CONSTRAINT contracts_agreed_value_check CHECK (agreed_value > 0) NOT VALID,
  ADD CONSTRAINT contracts_quantity_or_value_check
    CHECK (num_nonnulls(quantity, agreed_value) = 1) NOT VALID,
  ADD CONSTRAINT contracts_board_price_check
    CHECK (pricing <> 'board_price' OR (kind = 'sale' AND agreed_value IS NOT NULL)) NOT VALID;
