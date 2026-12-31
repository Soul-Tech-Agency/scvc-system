-- Only widens: every row that passes still passes, none changes.
SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
  item record;
  def text;
BEGIN
  FOR item IN
    SELECT * FROM (VALUES
      ('inventory.grain_debt_actions', 'grain_debt_actions_reason_check', '<= 200)', '<= 10000)'),
      ('inventory.grain_debt_actions', 'grain_debt_actions_reversal_reason_check', '<= 200)', '<= 10000)')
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
