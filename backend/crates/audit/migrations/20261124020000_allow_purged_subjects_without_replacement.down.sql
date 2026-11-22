SET LOCAL lock_timeout = '5s';

ALTER TABLE audit.purged_subjects DROP CONSTRAINT IF EXISTS purged_subjects_company_replacement_check;

ALTER TABLE audit.purged_subjects ADD CONSTRAINT purged_subjects_replacement_check
  CHECK ((kind = 'company') = (replacement_id IS NULL)) NOT VALID;
