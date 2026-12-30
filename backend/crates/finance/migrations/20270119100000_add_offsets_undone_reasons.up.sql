SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.offsets IN ACCESS EXCLUSIVE MODE;

SELECT finance.assert_offsets_checks_known();

DO $$
DECLARE
  def text := pg_get_functiondef('finance.assert_offsets_checks_known()'::regprocedure);
BEGIN
  IF md5(def) <> 'c05c6ddec9dbcbd075b434b7ff219008' THEN
    RAISE EXCEPTION 'finance.assert_offsets_checks_known() is not the version of 20270108130000; % expects it before widening it',
      '20270119100000_add_offsets_undone_reasons';
  END IF;
  EXECUTE replace(def, $t$'withholding_left_month', 'contract_changed'$t$,
    $t$'withholding_left_month', 'contract_changed', 'purchase_undone', 'purchase_rejected', 'input_purchase_undone', 'withdrawal_undone', 'withdrawal_canceled', 'freight_undone', 'statement_reversed'$t$);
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
  codes := codes || ARRAY['purchase_undone', 'purchase_rejected', 'input_purchase_undone',
                          'withdrawal_undone', 'withdrawal_canceled', 'freight_undone',
                          'statement_reversed'];
  EXECUTE format(
    'ALTER TABLE finance.offsets DROP CONSTRAINT offsets_reason_code_check,
       ADD CONSTRAINT offsets_reason_code_check
         CHECK (reason_code IS NULL OR (purpose = ''reversal'' AND reason_code IN (%s)))',
    (SELECT string_agg(quote_literal(c.value), ', ' ORDER BY c.n)
       FROM unnest(codes) WITH ORDINALITY AS c(value, n)));
END $$;

SELECT finance.assert_offsets_checks_known();
