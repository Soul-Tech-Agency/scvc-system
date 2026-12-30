SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.commission_reversals IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  codes text[];
  kept bigint;
BEGIN
  SELECT count(*) INTO kept FROM finance.commission_reversals
   WHERE reason_code = 'not_charged' OR offset_id IS NOT NULL;
  IF kept > 0 THEN
    RAISE EXCEPTION 'finance.commission_reversals: % reversed with a "Não cobrar"; the down would lose their reason',
      kept;
  END IF;
  SELECT array_agg(m.value[1] ORDER BY m.n) INTO codes
    FROM pg_constraint c,
         regexp_matches(pg_get_constraintdef(c.oid), $re$'([a-z_]+)'$re$, 'g')
           WITH ORDINALITY AS m(value, n)
   WHERE c.conrelid = 'finance.commission_reversals'::regclass
     AND c.conname = 'commission_reversals_reason_check' AND m.value[1] <> 'not_charged';
  EXECUTE format(
    'ALTER TABLE finance.commission_reversals DROP CONSTRAINT commission_reversals_reason_check,
       ADD CONSTRAINT commission_reversals_reason_check
         CHECK (reason_code IN (%s) AND length(reason) BETWEEN 1 AND 200)',
    (SELECT string_agg(quote_literal(c.value), ', ' ORDER BY c.n)
       FROM unnest(codes) WITH ORDINALITY AS c(value, n)));
END $$;

DROP INDEX finance.commission_reversals_offset_idx;
ALTER TABLE finance.commission_reversals
  DROP CONSTRAINT commission_reversals_offset_fkey,
  DROP CONSTRAINT commission_reversals_offset_check,
  DROP COLUMN offset_id;
