-- Only widens: every row that passes still passes, none changes.
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.offsets IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  item record;
  def text;
BEGIN
  FOR item IN
    SELECT * FROM (VALUES
      ('finance.offsets', 'offsets_reason_check', '<= 200)', '<= 10000)'),
      ('finance.offsets', 'offsets_reversal_reason_check', '<= 200)', '<= 10000)'),
      ('finance.shareholder_bill_marks', 'shareholder_bill_marks_reason_check', '<= 200)', '<= 10000)'),
      ('finance.waiver_shortfall_charges', 'waiver_shortfall_charges_reason_check', '<= 500)', '<= 10000)'),
      ('finance.sale_allocations', 'sale_allocations_note_length_check', '<= 500)', '<= 10000)'),
      ('finance.withdrawal_waiver_allocations', 'withdrawal_waiver_allocations_note_length_check', '<= 500)', '<= 10000)'),
      ('finance.commission_reversals', 'commission_reversals_reason_check', '<= 200)', '<= 10000)'),
      ('finance.documents', 'documents_description_check', '<= 200)', '<= 10000)')
    ) AS t(target, name, was, becomes)
  LOOP
    SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
     WHERE conrelid = item.target::regclass AND conname = item.name;
    IF def IS NULL OR position(item.was IN def) = 0 THEN
      RAISE EXCEPTION '% is not in a known shape: %', item.name, def;
    END IF;
    EXECUTE format('ALTER TABLE %s DROP CONSTRAINT %I, ADD CONSTRAINT %I %s NOT VALID',
      item.target, item.name, item.name, replace(def, item.was, item.becomes));
  END LOOP;
END $$;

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
  def text;
BEGIN
  def := live;
  IF md5(replace(replace(def,
       $t$, 'contract_reopened'$t$, ''),
       $t$, 'purchase_undone', 'purchase_rejected', 'input_purchase_undone', 'withdrawal_undone', 'withdrawal_canceled', 'freight_undone', 'statement_reversed'$t$,
       '')) <> 'c05c6ddec9dbcbd075b434b7ff219008'
     OR position(today IN def) = 0 OR position(today_reversal IN def) = 0
     OR position(wide IN def) > 0 THEN
    RAISE EXCEPTION 'finance.assert_offsets_checks_known() is not in a known version; % stops',
      '20270214100000_widen_long_texts';
  END IF;
  EXECUTE replace(replace(def, today, wide), today_reversal, wide_reversal);
END $$;

SELECT finance.assert_offsets_checks_known();
