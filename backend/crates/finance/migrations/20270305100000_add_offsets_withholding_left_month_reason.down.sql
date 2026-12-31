SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.offsets IN ACCESS EXCLUSIVE MODE;

SELECT finance.assert_offsets_checks_known();

DO $$
DECLARE
  codes text[];
  kept bigint;
BEGIN
  SELECT count(*) INTO kept FROM finance.offsets WHERE reason_code = 'withholding_left_month';
  IF kept > 0 THEN
    RAISE EXCEPTION 'finance.offsets: % reversals of a withholding that left its month; the down would lose their reason',
      kept;
  END IF;
  SELECT array_agg(m.value[1] ORDER BY m.n) INTO codes
    FROM pg_constraint c,
         regexp_matches(pg_get_constraintdef(c.oid), $re$'([a-z_]+)'::text$re$, 'g')
           WITH ORDINALITY AS m(value, n)
   WHERE c.conrelid = 'finance.offsets'::regclass AND c.conname = 'offsets_reason_code_check'
     AND m.value[1] <> 'reversal' AND m.value[1] <> 'withholding_left_month';
  EXECUTE format(
    'ALTER TABLE finance.offsets DROP CONSTRAINT offsets_reason_code_check,
       ADD CONSTRAINT offsets_reason_code_check
         CHECK (reason_code IS NULL OR (purpose = ''reversal'' AND reason_code IN (%s)))',
    (SELECT string_agg(quote_literal(c.value), ', ' ORDER BY c.n)
       FROM unnest(codes) WITH ORDINALITY AS c(value, n)));
END $$;

SELECT finance.assert_offsets_checks_known();
