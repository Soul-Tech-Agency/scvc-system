SET LOCAL lock_timeout = '5s';

DROP TABLE payroll.revenue_codes;
DROP TABLE payroll.cost_centers;
DROP TABLE payroll.rubrics;
DROP TABLE payroll.charge_profile_third_parties;
DROP TABLE payroll.charge_profiles;
DROP TABLE payroll.documents;
DROP FUNCTION payroll.allow_only();
DROP FUNCTION payroll.forbid_truncate();
DROP FUNCTION payroll.forbid_change();
