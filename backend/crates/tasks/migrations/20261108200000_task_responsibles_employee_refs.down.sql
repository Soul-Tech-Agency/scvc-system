-- Lossy: an employee reference (partner_id) has no user_id to fall back to.
-- This refuses to run while any exists. Never run in production once one is written: fix forward.
SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM tasks.task_responsibles WHERE partner_id IS NOT NULL) THEN
    RAISE EXCEPTION 'tasks.task_responsibles holds employee references (partner_id); fix forward instead of reverting';
  END IF;
END
$$;

ALTER TABLE tasks.task_responsibles DROP CONSTRAINT task_responsibles_one_person;

ALTER TABLE tasks.task_responsibles ALTER COLUMN user_id SET NOT NULL;

ALTER TABLE tasks.task_responsibles ADD CONSTRAINT task_responsibles_pkey PRIMARY KEY (task_id, user_id);

DROP INDEX tasks.task_responsibles_partner_id_idx;
DROP INDEX tasks.task_responsibles_task_partner_key;
DROP INDEX tasks.task_responsibles_task_user_key;

ALTER TABLE tasks.task_responsibles DROP COLUMN partner_id;
