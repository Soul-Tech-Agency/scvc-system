SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.titles, finance.commissions, finance.commission_reversals,
           finance.broker_debit_proposals IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  target RECORD;
  def TEXT;
  live TEXT[];
BEGIN
  IF EXISTS (SELECT 1 FROM finance.commission_reversals)
     OR EXISTS (SELECT 1 FROM finance.broker_debit_proposals)
     OR EXISTS (SELECT 1 FROM finance.commissions WHERE status = 'reversed')
     OR EXISTS (SELECT 1 FROM finance.titles WHERE origin = 'broker_debit') THEN
    RAISE EXCEPTION 'finance has reversed commissions or broker debits: this migration does not go back';
  END IF;
  FOR target IN
    SELECT * FROM (VALUES
      ('titles', 'titles_origin_check', 'origin', 'broker_debit'),
      ('commissions', 'commissions_status_check', 'status', 'reversed')
    ) AS t (rel, name, col, added)
  LOOP
    SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
    WHERE conrelid = format('finance.%I', target.rel)::regclass AND contype = 'c'
      AND conname = target.name;
    SELECT array_agg(v[1] ORDER BY n) INTO live
    FROM regexp_matches(def, '''([a-z_]+)''', 'g') WITH ORDINALITY AS m (v, n);
    IF live IS NULL OR NOT target.added = ANY (live) THEN
      RAISE EXCEPTION '% is not in a known shape (values %): %', target.name, live, def;
    END IF;
    EXECUTE format('ALTER TABLE finance.%I RENAME CONSTRAINT %I TO %I',
      target.rel, target.name, target.name || '_old');
    EXECUTE format('ALTER TABLE finance.%I ADD CONSTRAINT %I CHECK (%I IN (%s))',
      target.rel, target.name, target.col,
      (SELECT string_agg(quote_literal(v), ', ' ORDER BY n)
       FROM unnest(live) WITH ORDINALITY AS m (v, n) WHERE v <> target.added));
    EXECUTE format('ALTER TABLE finance.%I DROP CONSTRAINT %I', target.rel, target.name || '_old');
  END LOOP;
END $$;

DROP TRIGGER commissions_reversed_has_reversal ON finance.commissions;
DROP TRIGGER commissions_reversed_one_way ON finance.commissions;
DROP TABLE finance.broker_debit_proposals;
DROP TABLE finance.commission_reversals;
DROP FUNCTION finance.check_commission_reversed();
DROP FUNCTION finance.guard_reversed_commission();
DROP FUNCTION finance.check_broker_debit_proposal();
DROP FUNCTION finance.check_commission_reversal_company();
DROP FUNCTION finance.guard_commission_reversal();
DROP INDEX finance.commissions_origin_active_key;
