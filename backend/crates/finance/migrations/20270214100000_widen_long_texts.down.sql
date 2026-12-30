-- Refused while a longer text exists: the narrower check is validated over every row.
SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
  item record;
  def text;
BEGIN
  FOR item IN
    SELECT * FROM (VALUES
      ('finance.offsets', 'offsets_reason_check', '<= 10000)', '<= 200)'),
      ('finance.offsets', 'offsets_reversal_reason_check', '<= 10000)', '<= 200)'),
      ('finance.shareholder_bill_marks', 'shareholder_bill_marks_reason_check', '<= 10000)', '<= 200)'),
      ('finance.waiver_shortfall_charges', 'waiver_shortfall_charges_reason_check', '<= 10000)', '<= 500)'),
      ('finance.sale_allocations', 'sale_allocations_note_length_check', '<= 10000)', '<= 500)'),
      ('finance.withdrawal_waiver_allocations', 'withdrawal_waiver_allocations_note_length_check', '<= 10000)', '<= 500)'),
      ('finance.commission_reversals', 'commission_reversals_reason_check', '<= 10000)', '<= 200)'),
      ('finance.documents', 'documents_description_check', '<= 10000)', '<= 200)')
    ) AS t(target, name, was, becomes)
  LOOP
    SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
     WHERE conrelid = item.target::regclass AND conname = item.name;
    IF def IS NULL OR position(item.was IN def) = 0 THEN
      RAISE EXCEPTION '% is not in a known shape: %', item.name, def;
    END IF;
    EXECUTE format('ALTER TABLE %s DROP CONSTRAINT %I, ADD CONSTRAINT %I %s',
      item.target, item.name, item.name, replace(def, item.was, item.becomes));
  END LOOP;
END $$;
