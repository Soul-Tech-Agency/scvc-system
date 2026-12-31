-- One more reason of a reversal, read before any version writes it: every row that passes still
-- passes, none changes. assert_offsets_checks_known() has known it since 20270108130000.
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.offsets IN ACCESS EXCLUSIVE MODE;

SELECT finance.assert_offsets_checks_known();

DO $$
DECLARE
  codes text[];
BEGIN
  SELECT array_agg(m.value[1] ORDER BY m.n) INTO codes
    FROM pg_constraint c,
         regexp_matches(pg_get_constraintdef(c.oid), $re$'([a-z_]+)'::text$re$, 'g')
           WITH ORDINALITY AS m(value, n)
   WHERE c.conrelid = 'finance.offsets'::regclass AND c.conname = 'offsets_reason_code_check'
     AND m.value[1] <> 'reversal';
  codes := codes || ARRAY['withholding_left_month'];
  EXECUTE format(
    'ALTER TABLE finance.offsets DROP CONSTRAINT offsets_reason_code_check,
       ADD CONSTRAINT offsets_reason_code_check
         CHECK (reason_code IS NULL OR (purpose = ''reversal'' AND reason_code IN (%s)))',
    (SELECT string_agg(quote_literal(c.value), ', ' ORDER BY c.n)
       FROM unnest(codes) WITH ORDINALITY AS c(value, n)));
END $$;

SELECT finance.assert_offsets_checks_known();
