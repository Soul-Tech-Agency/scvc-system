-- Lossy: an employee caretaker (partner_id) has no user_id to fall back to.
-- This refuses to run while any exists. Never run in production once one is written: fix forward.
SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM tasks.sector_caretakers WHERE partner_id IS NOT NULL) THEN
    RAISE EXCEPTION 'tasks.sector_caretakers holds employee references (partner_id); fix forward instead of reverting';
  END IF;
END
$$;

ALTER TABLE tasks.sector_caretakers DROP CONSTRAINT sector_caretakers_one_person;

ALTER TABLE tasks.sector_caretakers ALTER COLUMN user_id SET NOT NULL;

ALTER TABLE tasks.sector_caretakers ADD CONSTRAINT sector_caretakers_pkey PRIMARY KEY (sector_id, user_id);

DROP INDEX tasks.sector_caretakers_partner_id_idx;
DROP INDEX tasks.sector_caretakers_sector_partner_key;
DROP INDEX tasks.sector_caretakers_sector_user_key;

ALTER TABLE tasks.sector_caretakers DROP COLUMN partner_id;
