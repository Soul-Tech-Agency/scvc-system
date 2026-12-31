SET LOCAL lock_timeout = '5s';

ALTER TABLE tasks.tasks ALTER COLUMN area_id DROP NOT NULL;

ALTER TABLE tasks.task_responsibles
  ADD COLUMN assigned_at TIMESTAMPTZ NULL,
  ADD COLUMN assigned_by UUID NULL,
  ADD COLUMN seen_at     TIMESTAMPTZ NULL;
