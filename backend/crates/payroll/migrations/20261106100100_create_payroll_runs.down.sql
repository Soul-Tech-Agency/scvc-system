SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM payroll.run_versions)
     OR EXISTS (SELECT 1 FROM payroll.runs)
     OR EXISTS (SELECT 1 FROM payroll.run_documents)
     OR EXISTS (SELECT 1 FROM payroll.imports)
     OR EXISTS (SELECT 1 FROM payroll.import_mappings) THEN
    RAISE EXCEPTION 'payroll has runs, run documents, imports or mappings; refusing to drop them';
  END IF;
END $$;

DROP VIEW payroll.provision_bases;
DROP VIEW payroll.run_totals;
DROP VIEW payroll.run_version_totals;
DROP VIEW payroll.run_employee_totals;
DROP VIEW payroll.current_run_versions;
DROP TABLE payroll.run_rubric_lines;
DROP TABLE payroll.run_employees;
DROP TABLE payroll.run_documents;
DROP TABLE payroll.run_versions;
DROP TABLE payroll.runs;
DROP TABLE payroll.imports;
DROP TABLE payroll.import_mappings;
