SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM payroll.inbox)
     OR EXISTS (SELECT 1 FROM payroll.documents)
     OR EXISTS (SELECT 1 FROM payroll.charge_profiles)
     OR EXISTS (SELECT 1 FROM payroll.rubrics)
     OR EXISTS (SELECT 1 FROM payroll.cost_centers)
     OR EXISTS (SELECT 1 FROM payroll.revenue_codes)
     OR EXISTS (SELECT 1 FROM payroll.import_mappings)
     OR EXISTS (SELECT 1 FROM payroll.runs)
     OR EXISTS (SELECT 1 FROM payroll.guides)
     OR EXISTS (SELECT 1 FROM payroll.guide_titles)
     OR EXISTS (SELECT 1 FROM payroll.allocations)
     OR EXISTS (SELECT 1 FROM payroll.provision_openings) THEN
    RAISE EXCEPTION 'payroll has data; refusing to undo its guards';
  END IF;
END $$;

DROP TABLE payroll.inbox;

DROP TRIGGER run_rubric_lines_open ON payroll.run_rubric_lines;
DROP TRIGGER run_employees_open ON payroll.run_employees;
DROP FUNCTION payroll.check_version_open();
DROP TRIGGER import_mappings_update ON payroll.import_mappings;
DROP TRIGGER revenue_codes_update ON payroll.revenue_codes;
DROP TRIGGER cost_centers_update ON payroll.cost_centers;
DROP TRIGGER rubrics_update ON payroll.rubrics;
DROP FUNCTION payroll.keep_identity();

CREATE OR REPLACE FUNCTION payroll.forbid_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF TG_OP = 'DELETE'
     AND OLD.company_id::text = coalesce(current_setting('payroll.purging_company', true), '') THEN
    RETURN OLD;
  END IF;
  RAISE EXCEPTION 'payroll.%: % of recorded payroll facts is not allowed', TG_TABLE_NAME, TG_OP
    USING ERRCODE = 'restrict_violation';
END $$;

DROP INDEX payroll.guide_titles_guide_idx;
ALTER TABLE payroll.guide_titles
  DROP CONSTRAINT guide_titles_pkey,
  DROP COLUMN id,
  ADD CONSTRAINT guide_titles_pkey PRIMARY KEY (company_id, guide_id, title_id, linked_at);
