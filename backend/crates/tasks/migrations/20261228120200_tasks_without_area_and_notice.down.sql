-- Never run in production once a task has no area: fix forward. The notices are lost.
SET LOCAL lock_timeout = '5s';

LOCK TABLE tasks.tasks IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM tasks.tasks WHERE area_id IS NULL) THEN
    RAISE EXCEPTION 'tasks.tasks holds tasks without an area; fix forward instead of reverting';
  END IF;
END
$$;

ALTER TABLE tasks.tasks ALTER COLUMN area_id SET NOT NULL;

ALTER TABLE tasks.task_responsibles
  DROP COLUMN seen_at,
  DROP COLUMN assigned_by,
  DROP COLUMN assigned_at;
