SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM payroll.guide_titles) THEN
    RAISE EXCEPTION 'payroll.guide_titles has rows; the surrogate key migration expects it empty';
  END IF;
END $$;

ALTER TABLE payroll.guide_titles
  DROP CONSTRAINT guide_titles_pkey,
  ADD COLUMN id UUID NOT NULL,
  ADD CONSTRAINT guide_titles_pkey PRIMARY KEY (id);
CREATE INDEX guide_titles_guide_idx ON payroll.guide_titles (company_id, guide_id);

CREATE OR REPLACE FUNCTION payroll.forbid_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF TG_OP = 'DELETE'
     AND coalesce(current_setting('payroll.purging_company', true), '')
         = OLD.company_id::text || ':' || txid_current()::text THEN
    RETURN OLD;
  END IF;
  RAISE EXCEPTION 'payroll.%: % of recorded payroll facts is not allowed', TG_TABLE_NAME, TG_OP
    USING ERRCODE = 'restrict_violation';
END $$;

CREATE TABLE payroll.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);

CREATE FUNCTION payroll.keep_identity() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.id IS DISTINCT FROM OLD.id OR NEW.company_id IS DISTINCT FROM OLD.company_id THEN
    RAISE EXCEPTION 'payroll.%: id and company_id never change', TG_TABLE_NAME
      USING ERRCODE = 'restrict_violation';
  END IF;
  RETURN NEW;
END $$;

CREATE TRIGGER rubrics_update BEFORE UPDATE ON payroll.rubrics
  FOR EACH ROW EXECUTE FUNCTION payroll.keep_identity();
CREATE TRIGGER cost_centers_update BEFORE UPDATE ON payroll.cost_centers
  FOR EACH ROW EXECUTE FUNCTION payroll.keep_identity();
CREATE TRIGGER revenue_codes_update BEFORE UPDATE ON payroll.revenue_codes
  FOR EACH ROW EXECUTE FUNCTION payroll.keep_identity();
CREATE TRIGGER import_mappings_update BEFORE UPDATE ON payroll.import_mappings
  FOR EACH ROW EXECUTE FUNCTION payroll.keep_identity();

CREATE FUNCTION payroll.check_version_open() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE version_id UUID;
BEGIN
  IF TG_TABLE_NAME = 'run_employees' THEN
    version_id := NEW.run_version_id;
  ELSE
    SELECT e.run_version_id INTO version_id FROM payroll.run_employees e
    WHERE e.company_id = NEW.company_id AND e.id = NEW.run_employee_id;
  END IF;
  IF EXISTS (
    SELECT 1 FROM payroll.run_versions v
    WHERE v.company_id = NEW.company_id AND v.id = version_id
      AND (v.kind = 'reversal'
           OR EXISTS (SELECT 1 FROM payroll.run_versions later
                      WHERE later.company_id = v.company_id AND later.run_id = v.run_id
                        AND later.number > v.number))
  ) THEN
    RAISE EXCEPTION 'payroll.%: run version % is closed', TG_TABLE_NAME, version_id
      USING ERRCODE = 'restrict_violation';
  END IF;
  RETURN NEW;
END $$;

CREATE TRIGGER run_employees_open BEFORE INSERT ON payroll.run_employees
  FOR EACH ROW EXECUTE FUNCTION payroll.check_version_open();
CREATE TRIGGER run_rubric_lines_open BEFORE INSERT ON payroll.run_rubric_lines
  FOR EACH ROW EXECUTE FUNCTION payroll.check_version_open();
