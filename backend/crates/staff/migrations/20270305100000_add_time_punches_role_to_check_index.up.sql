-- no-transaction
-- The picked roles nobody checked yet: the bell of every open tab looks for the oldest one.
-- CONCURRENTLY must be the only statement of the file.
CREATE INDEX CONCURRENTLY IF NOT EXISTS time_punches_role_to_check_idx
  ON staff.time_punches (company_id, punched_at)
  WHERE NOT disregarded AND chosen_role IS NOT NULL AND role_accepted IS NULL;
