-- #148: the charge of a contract closed short: its title origin, its two system categories, and what
-- was charged, kept on the contract. Only widens and adds; no row changes and nothing writes it yet.
SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
  target RECORD;
  def TEXT;
  live TEXT[];
BEGIN
  FOR target IN
    SELECT * FROM (VALUES
      ('titles', 'titles_origin_check', 'origin',
       ARRAY['manual', 'waiver_shortfall_charge', 'intercompany_refund_payable'],
       ARRAY['contract_shortfall']),
      ('categories', 'categories_system_key_check', 'system_key',
       ARRAY['grain_purchase', 'withheld_tax', 'intercompany_payable'],
       ARRAY['contract_shortfall_receivable', 'contract_shortfall_payable'])
    ) AS t (rel, name, col, known, added)
  LOOP
    SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
    WHERE conrelid = format('finance.%I', target.rel)::regclass AND contype = 'c'
      AND conname = target.name;
    SELECT array_agg(v[1] ORDER BY n) INTO live
    FROM regexp_matches(def, '''([a-z_]+)''', 'g') WITH ORDINALITY AS m (v, n);
    IF live IS NULL OR NOT live @> target.known OR live && target.added THEN
      RAISE EXCEPTION '% is not in a known shape (values %): %', target.name, live, def;
    END IF;
    EXECUTE format('ALTER TABLE finance.%I RENAME CONSTRAINT %I TO %I',
      target.rel, target.name, target.name || '_old');
    EXECUTE format('ALTER TABLE finance.%I ADD CONSTRAINT %I CHECK (%I IN (%s)) NOT VALID',
      target.rel, target.name, target.col,
      (SELECT string_agg(quote_literal(v), ', ' ORDER BY n)
       FROM unnest(live || target.added) WITH ORDINALITY AS m (v, n)));
    EXECUTE format('ALTER TABLE finance.%I DROP CONSTRAINT %I', target.rel, target.name || '_old');
  END LOOP;
END $$;

ALTER TABLE finance.contracts
  ADD COLUMN shortfall_owed_by TEXT,
  ADD COLUMN shortfall_quantity BIGINT,
  ADD COLUMN shortfall_contract_price BIGINT,
  ADD COLUMN shortfall_board_price BIGINT,
  ADD COLUMN shortfall_suggested_amount BIGINT,
  ADD COLUMN shortfall_amount BIGINT;

ALTER TABLE finance.contracts
  ADD CONSTRAINT contracts_shortfall_owed_by_check
    CHECK (shortfall_owed_by = 'partner' OR (shortfall_owed_by = 'company' AND kind = 'sale'))
    NOT VALID,
  ADD CONSTRAINT contracts_shortfall_positive_check
    CHECK (LEAST(shortfall_quantity, shortfall_contract_price, shortfall_board_price,
                 shortfall_suggested_amount, shortfall_amount) > 0) NOT VALID,
  ADD CONSTRAINT contracts_shortfall_check
    CHECK (
      (num_nonnulls(shortfall_owed_by, shortfall_quantity, shortfall_contract_price,
                    shortfall_board_price, shortfall_suggested_amount, shortfall_amount) = 0)
      OR (closed_at IS NOT NULL
          AND num_nonnulls(shortfall_owed_by, shortfall_quantity, shortfall_amount) = 3
          AND (shortfall_suggested_amount IS NULL
               OR num_nonnulls(shortfall_contract_price, shortfall_board_price) = 2))
    ) NOT VALID;
