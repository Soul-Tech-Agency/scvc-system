-- Opens both checks once, for the customer's credit (credit_use, credit_return) and the contract
-- advance (contract_advance). Only new values: every row that passes still passes, none changes.
-- Validated by the next migration.
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.offsets, finance.transactions IN ACCESS EXCLUSIVE MODE;

SELECT finance.assert_offsets_checks_known();

DO $$
DECLARE
  def text := pg_get_functiondef('finance.assert_offsets_checks_known()'::regprocedure);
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
BEGIN
  IF md5(replace(replace(replace(replace(def, wide, today), wide_reversal, today_reversal),
       $t$, 'contract_reopened'$t$, ''),
       $t$, 'purchase_undone', 'purchase_rejected', 'input_purchase_undone', 'withdrawal_undone', 'withdrawal_canceled', 'freight_undone', 'statement_reversed'$t$,
       '')) <> 'c05c6ddec9dbcbd075b434b7ff219008'
     OR position(known IN def) = 0 THEN
    RAISE EXCEPTION 'finance.assert_offsets_checks_known() is not in a known version; % stops',
      '20270219100000_widen_offsets_purpose_and_transactions_origin';
  END IF;
  EXECUTE replace(def, known, widened);
END $$;

DO $$
DECLARE
  purposes text[];
BEGIN
  SELECT array_agg(m.value[1] ORDER BY m.n) INTO purposes
    FROM pg_constraint c,
         regexp_matches(pg_get_constraintdef(c.oid), $re$'([a-z_]+)'::text$re$, 'g')
           WITH ORDINALITY AS m(value, n)
   WHERE c.conrelid = 'finance.offsets'::regclass AND c.conname = 'offsets_purpose_check';
  EXECUTE format(
    'ALTER TABLE finance.offsets DROP CONSTRAINT offsets_purpose_check,
       ADD CONSTRAINT offsets_purpose_check CHECK (purpose IN (%s)) NOT VALID',
    (SELECT string_agg(quote_literal(p.value), ', ' ORDER BY p.n)
       FROM unnest(purposes || ARRAY['credit_use', 'contract_advance'])
              WITH ORDINALITY AS p(value, n)));
END $$;

DO $$
DECLARE
  def text;
  origins text[];
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
   WHERE conrelid = 'finance.transactions'::regclass AND conname = 'transactions_origin_check';
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO origins
    FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS m;
  IF origins IS DISTINCT FROM ARRAY['card_bill', 'card_refund', 'intercompany', 'manual',
                                    'settlement', 'transfer'] THEN
    RAISE EXCEPTION 'transactions_origin_check is not in a known shape (origins %): %', origins, def;
  END IF;
  ALTER TABLE finance.transactions
    DROP CONSTRAINT transactions_origin_check,
    ADD CONSTRAINT transactions_origin_check
      CHECK (origin IN ('manual', 'settlement', 'transfer', 'intercompany', 'card_bill',
                        'card_refund', 'credit_return')) NOT VALID;
END $$;

SELECT finance.assert_offsets_checks_known();
