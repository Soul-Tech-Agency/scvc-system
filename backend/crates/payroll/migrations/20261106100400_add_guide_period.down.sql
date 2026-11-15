SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM payroll.guides WHERE period = 'thirteenth') THEN
    RAISE EXCEPTION 'payroll.guides has 13th guides; refusing to drop their period';
  END IF;
END $$;

DROP INDEX payroll.guides_competence_idx;
CREATE INDEX guides_competence_idx ON payroll.guides (company_id, competence) WHERE removed_at IS NULL;
ALTER TABLE payroll.guides DROP CONSTRAINT guides_period_check, DROP COLUMN period;
