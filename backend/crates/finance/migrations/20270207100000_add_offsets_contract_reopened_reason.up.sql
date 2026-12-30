SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.offsets IN ACCESS EXCLUSIVE MODE;

SELECT finance.assert_offsets_checks_known();

DO $$
DECLARE
  def text := pg_get_functiondef('finance.assert_offsets_checks_known()'::regprocedure);
BEGIN
  IF md5(replace(def,
       $t$, 'purchase_undone', 'purchase_rejected', 'input_purchase_undone', 'withdrawal_undone', 'withdrawal_canceled', 'freight_undone', 'statement_reversed'$t$,
       '')) <> 'c05c6ddec9dbcbd075b434b7ff219008'
     OR position($t$'statement_reversed'$t$ IN def) = 0 THEN
    RAISE EXCEPTION 'finance.assert_offsets_checks_known() is not the version of 20270119120000; % expects it before widening it',
      '20270207100000_add_offsets_contract_reopened_reason';
  END IF;
  EXECUTE replace(def, $t$'freight_undone', 'statement_reversed'$t$,
    $t$'freight_undone', 'statement_reversed', 'contract_reopened'$t$);
END $$;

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
  codes := codes || ARRAY['contract_reopened'];
  EXECUTE format(
    'ALTER TABLE finance.offsets DROP CONSTRAINT offsets_reason_code_check,
       ADD CONSTRAINT offsets_reason_code_check
         CHECK (reason_code IS NULL OR (purpose = ''reversal'' AND reason_code IN (%s)))',
    (SELECT string_agg(quote_literal(c.value), ', ' ORDER BY c.n)
       FROM unnest(codes) WITH ORDINALITY AS c(value, n)));
END $$;

SELECT finance.assert_offsets_checks_known();
