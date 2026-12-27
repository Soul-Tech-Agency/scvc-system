SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.contracts, finance.titles, finance.categories IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  target RECORD;
  def TEXT;
  live TEXT[];
BEGIN
  IF EXISTS (SELECT 1 FROM finance.contracts WHERE shortfall_owed_by IS NOT NULL)
     OR EXISTS (SELECT 1 FROM finance.titles WHERE origin = 'contract_shortfall')
     OR EXISTS (SELECT 1 FROM finance.categories
                WHERE system_key IN ('contract_shortfall_receivable', 'contract_shortfall_payable')) THEN
    RAISE EXCEPTION 'finance has charges of contracts closed short: this migration does not go back';
  END IF;
  FOR target IN
    SELECT * FROM (VALUES
      ('titles', 'titles_origin_check', 'origin', ARRAY['contract_shortfall']),
      ('categories', 'categories_system_key_check', 'system_key',
       ARRAY['contract_shortfall_receivable', 'contract_shortfall_payable'])
    ) AS t (rel, name, col, added)
  LOOP
    SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
    WHERE conrelid = format('finance.%I', target.rel)::regclass AND contype = 'c'
      AND conname = target.name;
    SELECT array_agg(v[1] ORDER BY n) INTO live
    FROM regexp_matches(def, '''([a-z_]+)''', 'g') WITH ORDINALITY AS m (v, n);
    IF live IS NULL OR NOT live @> target.added THEN
      RAISE EXCEPTION '% is not in a known shape (values %): %', target.name, live, def;
    END IF;
    EXECUTE format('ALTER TABLE finance.%I RENAME CONSTRAINT %I TO %I',
      target.rel, target.name, target.name || '_old');
    EXECUTE format('ALTER TABLE finance.%I ADD CONSTRAINT %I CHECK (%I IN (%s))',
      target.rel, target.name, target.col,
      (SELECT string_agg(quote_literal(v), ', ' ORDER BY n)
       FROM unnest(live) WITH ORDINALITY AS m (v, n) WHERE v <> ALL (target.added)));
    EXECUTE format('ALTER TABLE finance.%I DROP CONSTRAINT %I', target.rel, target.name || '_old');
  END LOOP;
END $$;

ALTER TABLE finance.contracts
  DROP CONSTRAINT contracts_shortfall_check,
  DROP CONSTRAINT contracts_shortfall_positive_check,
  DROP CONSTRAINT contracts_shortfall_owed_by_check;

ALTER TABLE finance.contracts
  DROP COLUMN shortfall_owed_by,
  DROP COLUMN shortfall_quantity,
  DROP COLUMN shortfall_contract_price,
  DROP COLUMN shortfall_board_price,
  DROP COLUMN shortfall_suggested_amount,
  DROP COLUMN shortfall_amount;
