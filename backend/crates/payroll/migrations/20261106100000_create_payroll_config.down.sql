SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM payroll.documents)
     OR EXISTS (SELECT 1 FROM payroll.charge_profiles)
     OR EXISTS (SELECT 1 FROM payroll.charge_profile_third_parties)
     OR EXISTS (SELECT 1 FROM payroll.rubrics)
     OR EXISTS (SELECT 1 FROM payroll.cost_centers)
     OR EXISTS (SELECT 1 FROM payroll.revenue_codes) THEN
    RAISE EXCEPTION 'payroll has documents, charge profiles, rubrics, cost centers or revenue codes; refusing to drop them';
  END IF;
END $$;

DROP TABLE payroll.revenue_codes;
DROP TABLE payroll.cost_centers;
DROP TABLE payroll.rubrics;
DROP TABLE payroll.charge_profile_third_parties;
DROP TABLE payroll.charge_profiles;
DROP TABLE payroll.documents;
DROP FUNCTION payroll.allow_only();
DROP FUNCTION payroll.forbid_truncate();
DROP FUNCTION payroll.forbid_change();
