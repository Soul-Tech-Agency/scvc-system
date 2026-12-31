-- Refused while a row holds one of the new values: undoing would lose it.
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.offsets, finance.transactions IN ACCESS EXCLUSIVE MODE;

SELECT finance.assert_offsets_checks_known();

DO $$
DECLARE
  purposes text[];
BEGIN
  IF EXISTS (SELECT 1 FROM finance.offsets WHERE purpose IN ('credit_use', 'contract_advance'))
     OR EXISTS (SELECT 1 FROM finance.transactions WHERE origin = 'credit_return') THEN
    RAISE EXCEPTION 'a customer credit was used or returned, or an advance was deducted: undoing would lose it';
  END IF;
  SELECT array_agg(m.value[1] ORDER BY m.n) INTO purposes
    FROM pg_constraint c,
         regexp_matches(pg_get_constraintdef(c.oid), $re$'([a-z_]+)'::text$re$, 'g')
           WITH ORDINALITY AS m(value, n)
   WHERE c.conrelid = 'finance.offsets'::regclass AND c.conname = 'offsets_purpose_check'
     AND m.value[1] NOT IN ('credit_use', 'contract_advance');
  EXECUTE format(
    'ALTER TABLE finance.offsets DROP CONSTRAINT offsets_purpose_check,
       ADD CONSTRAINT offsets_purpose_check CHECK (purpose IN (%s))',
    (SELECT string_agg(quote_literal(p.value), ', ' ORDER BY p.n)
       FROM unnest(purposes) WITH ORDINALITY AS p(value, n)));
END $$;

ALTER TABLE finance.transactions
  DROP CONSTRAINT transactions_origin_check,
  ADD CONSTRAINT transactions_origin_check
    CHECK (origin IN ('manual', 'settlement', 'transfer', 'intercompany', 'card_bill',
                      'card_refund'));

DO $$
DECLARE
  live text := pg_get_functiondef('finance.assert_offsets_checks_known()'::regprocedure);
  today CONSTANT text := $t$item.name = 'offsets_reason_check' AND body <> reason_bound$t$;
  today_reversal CONSTANT text :=
    $t$item.name = 'offsets_reversal_reason_check' AND body <> reversal_reason_bound$t$;
  wide CONSTANT text := today
    || $t$ AND body <> replace(reason_bound, '<= 200)', '<= 10000)')$t$;
  wide_reversal CONSTANT text := today_reversal
    || $t$ AND body <> replace(reversal_reason_bound, '<= 200)', '<= 10000)')$t$;
  known CONSTANT text := $t$    'intercompany_refund'
  ];$t$;
  widened CONSTANT text := $t$    'intercompany_refund', 'credit_use', 'contract_advance'
  ];$t$;
  def text := replace(live, widened, known);
BEGIN
  IF position(widened IN live) = 0 THEN
    RAISE EXCEPTION 'finance.assert_offsets_checks_known() does not know the new purposes; nothing to take back';
  END IF;
  IF md5(replace(replace(replace(replace(def, wide, today), wide_reversal, today_reversal),
       $t$, 'contract_reopened'$t$, ''),
       $t$, 'purchase_undone', 'purchase_rejected', 'input_purchase_undone', 'withdrawal_undone', 'withdrawal_canceled', 'freight_undone', 'statement_reversed'$t$,
       '')) <> 'c05c6ddec9dbcbd075b434b7ff219008'
     OR position(known IN def) = 0 THEN
    RAISE EXCEPTION 'finance.assert_offsets_checks_known() is not in a known version; % stops',
      '20270219100000_widen_offsets_purpose_and_transactions_origin';
  END IF;
  EXECUTE def;
END $$;

SELECT finance.assert_offsets_checks_known();
