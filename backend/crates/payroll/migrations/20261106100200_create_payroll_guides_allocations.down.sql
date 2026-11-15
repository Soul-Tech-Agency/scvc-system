SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM payroll.run_versions)
     OR EXISTS (SELECT 1 FROM payroll.guides)
     OR EXISTS (SELECT 1 FROM payroll.guide_titles)
     OR EXISTS (SELECT 1 FROM payroll.guide_lines)
     OR EXISTS (SELECT 1 FROM payroll.allocations)
     OR EXISTS (SELECT 1 FROM payroll.provision_openings) THEN
    RAISE EXCEPTION 'payroll has recorded runs, guides, allocations or openings; refusing to drop them';
  END IF;
END $$;

DROP TABLE payroll.provision_openings;
DROP TABLE payroll.allocation_shares;
DROP TABLE payroll.allocations;
DROP FUNCTION payroll.allocation_shares_total();
DROP FUNCTION payroll.allocations_total();
DROP FUNCTION payroll.check_allocation_total(UUID);
DROP TABLE payroll.guide_lines;
DROP TABLE payroll.guide_titles;
DROP TABLE payroll.guides;
