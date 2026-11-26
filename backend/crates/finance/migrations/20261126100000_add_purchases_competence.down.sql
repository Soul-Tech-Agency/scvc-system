-- Refuses while any purchase's competence differs from its purchased_on month: dropping the
-- columns would lose the months moved.
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.purchases IN SHARE ROW EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM finance.purchases
    WHERE competence IS NOT NULL
      AND competence <> date_trunc('month', purchased_on::timestamp)::date
  ) THEN
    RAISE EXCEPTION 'purchases have a moved competence: the competence migration cannot be reverted';
  END IF;
END $$;

ALTER TABLE finance.purchases
  DROP COLUMN competence_warnings,
  DROP COLUMN competence_pending_reason,
  DROP COLUMN competence_pending,
  DROP COLUMN competence_source,
  DROP COLUMN competence;
